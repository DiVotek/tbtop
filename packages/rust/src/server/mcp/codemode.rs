//! Codemode (experimental): the `run` tool. The agent sends the body of a JavaScript function
//! that calls the other tools of the server as `admin.search(args)`, `admin.query(args)`,
//! `admin.execute(args)` and each host tool by its camelCase name, in a fresh QuickJS sandbox.
//! Each call goes through the same tool code as a direct call: same auth, same refusals.
//! Node: `McpConfig.codemode`, Go: `mcp.Config.Codemode`; the description and the answers read
//! the same in every stack.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use regex::Regex;
use rquickjs::allocator::{Allocator, RustAllocator};
use rquickjs::convert::Coerced;
use rquickjs::function::Opt;
use rquickjs::{CaughtError, Context, Ctx, Exception, Function, Object, Runtime};
use serde_json::{Map, Value, json};
use tokio::sync::mpsc;

/// Log lines kept per run, and characters per line: a runaway loop cannot flood the answer.
const MAX_LOG_LINES: usize = 200;
const MAX_LOG_LINE: usize = 2000;

/// Turns on the `run` tool ([`McpConfig::codemode`](super::McpConfig::codemode)).
///
/// Experimental: the tool's name, arguments and answer may change in a minor.
#[derive(Debug, Clone)]
pub struct Codemode {
    timeout: Duration,
    max_calls: usize,
    memory_bytes: usize,
}

impl Default for Codemode {
    fn default() -> Self {
        Self::new()
    }
}

impl Codemode {
    /// 20 s, 500 calls and a 64 MiB heap per script.
    #[must_use]
    pub fn new() -> Self {
        Self {
            timeout: Duration::from_secs(20),
            max_calls: 500,
            memory_bytes: 64 << 20,
        }
    }

    /// A script's wall time, counted from when it starts.
    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// How many tool calls one script may make.
    #[must_use]
    pub fn max_calls(mut self, max_calls: usize) -> Self {
        self.max_calls = max_calls;
        self
    }

    /// The heap limit of one sandbox.
    #[must_use]
    pub fn memory_bytes(mut self, bytes: usize) -> Self {
        self.memory_bytes = bytes;
        self
    }

    /// The `run` entry of `tools/list`, over the tools a script may call.
    pub(crate) fn entry(&self, tools: &[Value]) -> Value {
        json!({
            "name": "run",
            "description": self.describe(tools),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "code": { "type": "string", "description": "The body of a function: statements, ending with `return ...`." },
                },
                "required": ["code"],
            },
            "annotations": run_annotations(tools),
        })
    }

    fn describe(&self, tools: &[Value]) -> String {
        format!(
            "Experimental. Run JavaScript (ES2020 syntax, synchronous) against this admin panel, for work that takes many calls: loops, bulk edits, reading many rows. \
The tools are functions on `admin` taking the tool's arguments and returning its answer; a refusal throws an Error whose message is the tool's JSON answer ({{message, errors?}}). \
`return` a value to get it back; console.log lines come back too. Fresh sandbox each run, no network or files, and no transaction: each call takes effect as it returns, \
so when the script stops on an error the earlier calls stay done (the error names how many ran; read the data before retrying). {}s and {} calls at most.\n\n{}\n",
            seconds(self.timeout),
            self.max_calls,
            declaration(tools)
        )
    }

    /// Starts one script over `tools` on a blocking thread; its calls come back through
    /// [`Script::next`], to run in the request's own task. `Err` is the answer to a script
    /// that cannot start.
    pub(crate) fn start(&self, code: &str, tools: &[Value]) -> Result<Script, Value> {
        if code.trim().is_empty() {
            return Err(answer(
                &json!({ "message": "Pass the script as `code`." }),
                true,
            ));
        }
        let names: Vec<String> = tools
            .iter()
            .filter_map(|tool| tool["name"].as_str().map(str::to_string))
            .collect();
        let (requests, incoming) = mpsc::unbounded_channel::<HostCall>();
        let limits = self.clone();
        let code = code.to_string();
        let task = tokio::task::spawn_blocking(move || execute(&code, &names, &limits, &requests));
        Ok(Script { incoming, task })
    }
}

/// A running script.
pub(crate) struct Script {
    incoming: mpsc::UnboundedReceiver<HostCall>,
    task: tokio::task::JoinHandle<Outcome>,
}

impl Script {
    /// The script's next tool call, or `None` once it has finished.
    pub(crate) async fn next(&mut self) -> Option<HostCall> {
        self.incoming.recv().await
    }

    /// The `run` answer, once [`Script::next`] gave `None`.
    pub(crate) async fn finish(self) -> Value {
        self.task
            .await
            .unwrap_or_else(|_| Outcome {
                value: Err("The script crashed.".into()),
                logs: Vec::new(),
                calls: 0,
            })
            .answer()
    }
}

/// A script that may call only read tools reads too; otherwise `run` may change anything.
fn run_annotations(tools: &[Value]) -> Value {
    if tools
        .iter()
        .all(|tool| tool["annotations"]["readOnlyHint"] == json!(true))
    {
        json!({ "readOnlyHint": true })
    } else {
        json!({ "readOnlyHint": false, "destructiveHint": true })
    }
}

fn seconds(duration: Duration) -> String {
    let secs = duration.as_secs_f64();
    if secs.fract() == 0.0 {
        format!("{secs:.0}")
    } else {
        format!("{secs}")
    }
}

/// One call from the script: the tool (by its MCP name), its arguments as JSON, and where the
/// answer goes (whether it is an error, and its text).
pub(crate) struct HostCall {
    pub(crate) name: String,
    args: String,
    reply: std::sync::mpsc::SyncSender<(bool, String)>,
    deadline: Instant,
}

impl HostCall {
    /// When the script stops waiting for this call: past it, the answer is not wanted.
    pub(crate) fn deadline(&self) -> Instant {
        self.deadline
    }

    /// The arguments the script passed (an object; anything else is an empty one).
    pub(crate) fn args(&self) -> Map<String, Value> {
        match serde_json::from_str(&self.args) {
            Ok(Value::Object(args)) => args,
            _ => Map::new(),
        }
    }

    /// Hands the tool's MCP answer back to the script.
    pub(crate) fn reply(self, outcome: &Value) {
        let text = outcome["content"][0]["text"]
            .as_str()
            .unwrap_or("null")
            .to_string();
        let _ = self.reply.send((outcome["isError"] == json!(true), text));
    }
}

struct Outcome {
    /// The script's JSON, or why it stopped.
    value: Result<Option<String>, String>,
    logs: Vec<String>,
    calls: usize,
}

impl Outcome {
    fn answer(self) -> Value {
        match self.value {
            Ok(value) => {
                let result = value
                    .and_then(|text| serde_json::from_str(&text).ok())
                    .unwrap_or(Value::Null);
                answer(
                    &json!({ "result": result, "logs": self.logs, "calls": self.calls }),
                    false,
                )
            }
            Err(reason) => {
                let plural = if self.calls == 1 { "" } else { "s" };
                answer(
                    &json!({
                        "message": format!("The script stopped after {} call{plural}: {reason}", self.calls),
                        "logs": self.logs,
                        "calls": self.calls,
                    }),
                    true,
                )
            }
        }
    }
}

fn answer(body: &Value, is_error: bool) -> Value {
    let mut out = json!({ "content": [{ "type": "text", "text": body.to_string() }] });
    if is_error {
        out["isError"] = Value::Bool(true);
    }
    out
}

/// One script's calls and clock. Running out stops it for good: the interrupt handler sees
/// `halt`, so a script that catches the refusal still stops.
struct Budget {
    calls: usize,
    max: usize,
    deadline: Instant,
    timeout: Duration,
    stopped: Option<String>,
    halt: Arc<AtomicBool>,
}

impl Budget {
    fn spend(&mut self) -> Result<(), String> {
        if self.stopped.is_none() && self.calls >= self.max {
            self.stop(format!("The script made more than {} calls.", self.max));
        }
        if self.stopped.is_none() && Instant::now() > self.deadline {
            self.stop(format!("The script ran past {}s.", seconds(self.timeout)));
        }
        if let Some(reason) = &self.stopped {
            return Err(reason.clone());
        }
        self.calls += 1;
        Ok(())
    }

    /// Stops the script for running out of time, and says so.
    fn overdue(&mut self) -> String {
        let reason = format!(
            "The script ran past {}s while its last call was still running; that call may still complete.",
            seconds(self.timeout)
        );
        self.stop(reason.clone());
        reason
    }

    fn stop(&mut self, reason: String) {
        self.stopped = Some(reason);
        self.halt.store(true, Ordering::SeqCst);
    }
}

/// One sandbox's heap: what it holds, its limit, and whether it refused an allocation.
struct Heap {
    limit: usize,
    used: AtomicUsize,
    refused: AtomicBool,
}

impl Heap {
    /// Whether `more` bytes fit; a refusal is remembered.
    fn fits(&self, more: usize) -> bool {
        let fits = self.used.load(Ordering::SeqCst).saturating_add(more) <= self.limit;
        if !fits {
            self.refused.store(true, Ordering::SeqCst);
        }
        fits
    }
}

/// Rust's allocator, counted against the sandbox's limit (`set_memory_limit` does nothing
/// under a custom allocator).
struct Counted(Arc<Heap>);

// SAFETY: every call goes to `RustAllocator`, which upholds the trait's contract; this only
// counts the bytes and refuses (a null pointer, which the trait allows) past the limit.
unsafe impl Allocator for Counted {
    fn alloc(&mut self, size: usize) -> *mut u8 {
        if !self.0.fits(size) {
            return std::ptr::null_mut();
        }
        let ptr = RustAllocator.alloc(size);
        self.track(ptr, 0);
        ptr
    }

    fn calloc(&mut self, count: usize, size: usize) -> *mut u8 {
        if !self.0.fits(count.saturating_mul(size)) {
            return std::ptr::null_mut();
        }
        let ptr = RustAllocator.calloc(count, size);
        self.track(ptr, 0);
        ptr
    }

    unsafe fn dealloc(&mut self, ptr: *mut u8) {
        if !ptr.is_null() {
            // SAFETY: `ptr` came from this allocator, as the caller guarantees.
            let size = unsafe { RustAllocator::usable_size(ptr) };
            self.0.used.fetch_sub(size, Ordering::SeqCst);
            // SAFETY: as above.
            unsafe { RustAllocator.dealloc(ptr) };
        }
    }

    unsafe fn realloc(&mut self, ptr: *mut u8, new_size: usize) -> *mut u8 {
        // SAFETY: `ptr` (when not null) came from this allocator, as the caller guarantees.
        let old = if ptr.is_null() {
            0
        } else {
            unsafe { RustAllocator::usable_size(ptr) }
        };
        if new_size > old && !self.0.fits(new_size - old) {
            return std::ptr::null_mut();
        }
        // SAFETY: as above.
        let moved = unsafe { RustAllocator.realloc(ptr, new_size) };
        self.track(moved, old);
        moved
    }

    unsafe fn usable_size(ptr: *mut u8) -> usize {
        // SAFETY: forwarded under the caller's guarantee.
        unsafe { RustAllocator::usable_size(ptr) }
    }
}

impl Counted {
    /// Counts a new block of `ptr` that replaced `old` bytes (a failed one keeps them).
    fn track(&self, ptr: *mut u8, old: usize) {
        if ptr.is_null() {
            return;
        }
        // SAFETY: `ptr` was just returned by `RustAllocator`.
        let size = unsafe { RustAllocator::usable_size(ptr) };
        self.0.used.fetch_add(size, Ordering::SeqCst);
        self.0.used.fetch_sub(old, Ordering::SeqCst);
    }
}

/// Wraps the raw host functions: arguments go in as JSON, the answer comes back parsed, and
/// console.log prints as in the Node and Go runtimes.
const SETUP: &str = r#"(() => {
	const raw = __admin, log = __log;
	const print = (v) => typeof v === "string" ? v : (() => { try { return JSON.stringify(v); } catch { return String(v); } })();
	const admin = {};
	for (const name of Object.keys(raw)) {
		admin[name] = (args) => {
			if (args !== undefined && (args === null || typeof args !== "object" || Array.isArray(args))) throw new TypeError("admin." + name + "() takes an object of arguments.");
			return JSON.parse(raw[name](args === undefined ? undefined : JSON.stringify(args)));
		};
	}
	globalThis.admin = Object.freeze(admin);
	globalThis.console = Object.freeze({ log: (...v) => log(v.map(print).join(" ")) });
	delete globalThis.__admin;
	delete globalThis.__log;
})()"#;

/// Runs `code` in a fresh runtime, on the calling (blocking) thread.
fn execute(
    code: &str,
    names: &[String],
    limits: &Codemode,
    requests: &mpsc::UnboundedSender<HostCall>,
) -> Outcome {
    let failed = |reason: &str| Outcome {
        value: Err(reason.to_string()),
        logs: Vec::new(),
        calls: 0,
    };
    let heap = Arc::new(Heap {
        limit: limits.memory_bytes,
        used: AtomicUsize::new(0),
        refused: AtomicBool::new(false),
    });
    let Ok(runtime) = Runtime::new_with_alloc(Counted(Arc::clone(&heap))) else {
        return failed("The sandbox did not start.");
    };
    runtime.set_max_stack_size(1 << 20);
    let halt = Arc::new(AtomicBool::new(false));
    let deadline = Instant::now() + limits.timeout;
    let watch = Arc::clone(&halt);
    runtime.set_interrupt_handler(Some(Box::new(move || {
        watch.load(Ordering::SeqCst) || Instant::now() > deadline
    })));
    let Ok(context) = Context::full(&runtime) else {
        return failed("The sandbox did not start.");
    };
    let budget = Rc::new(RefCell::new(Budget {
        calls: 0,
        max: limits.max_calls,
        deadline,
        timeout: limits.timeout,
        stopped: None,
        halt,
    }));
    let logs = Rc::new(RefCell::new(Vec::<String>::new()));
    let value = context.with(|ctx| {
        install(&ctx, names, &budget, &logs, requests)
            .map_err(|_| "The sandbox did not start.".to_string())?;
        let source = format!("JSON.stringify((function () {{\n{code}\n}})() ?? null)");
        match CaughtError::catch(&ctx, ctx.eval::<Option<String>, _>(source)) {
            Ok(text) => Ok(text),
            Err(caught) => Err(reason(&caught, deadline, limits.memory_bytes)),
        }
    });
    // Out of memory, QuickJS may throw a bare null: the heap knows it refused.
    let value = value.map_err(|text| {
        if heap.refused.load(Ordering::SeqCst) {
            format!(
                "The script used more than {} MiB.",
                limits.memory_bytes >> 20
            )
        } else {
            text
        }
    });
    let budget = budget.borrow();
    Outcome {
        value: match &budget.stopped {
            Some(reason) => Err(reason.clone()),
            None => value,
        },
        logs: logs.take(),
        calls: budget.calls,
    }
}

/// What a failed script says: "TypeError: …", a plain Error's message, or a limit.
fn reason(caught: &CaughtError<'_>, deadline: Instant, memory_bytes: usize) -> String {
    if Instant::now() > deadline {
        return "The script ran out of time.".into();
    }
    let text = match caught {
        CaughtError::Exception(exception) => {
            let message = exception.message().unwrap_or_default();
            let name: Option<String> = exception.get("name").ok().flatten();
            match name.as_deref() {
                Some(name) if name != "Error" => format!("{name}: {message}"),
                _ => message,
            }
        }
        CaughtError::Value(value) => value
            .get::<Coerced<String>>()
            .map(|c| c.0)
            .unwrap_or_default(),
        CaughtError::Error(error) => error.to_string(),
    };
    if text.to_ascii_lowercase().contains("out of memory") {
        return format!("The script used more than {} MiB.", memory_bytes >> 20);
    }
    text
}

/// `admin.<camelName>` per tool and `console.log`, through the setup wrapper.
fn install<'js>(
    ctx: &Ctx<'js>,
    names: &[String],
    budget: &Rc<RefCell<Budget>>,
    logs: &Rc<RefCell<Vec<String>>>,
    requests: &mpsc::UnboundedSender<HostCall>,
) -> rquickjs::Result<()> {
    let raw = Object::new(ctx.clone())?;
    for name in names {
        let budget = Rc::clone(budget);
        let requests = requests.clone();
        let tool = name.clone();
        let function = Function::new(
            ctx.clone(),
            move |ctx: Ctx<'js>, args: Opt<rquickjs::Value<'js>>| -> rquickjs::Result<String> {
                let spent = budget.borrow_mut().spend();
                if let Err(reason) = spent {
                    return Err(Exception::throw_message(&ctx, &reason));
                }
                let (reply, answer) = std::sync::mpsc::sync_channel(1);
                let deadline = budget.borrow().deadline;
                let sent = requests.send(HostCall {
                    name: tool.clone(),
                    args: args
                        .0
                        .and_then(|v| v.as_string().and_then(|s| s.to_string().ok()))
                        .unwrap_or_else(|| "{}".into()),
                    reply,
                    deadline,
                });
                // A tool that never answers must not hold the sandbox past the deadline.
                let answered = sent
                    .map_err(|_| RecvTimeoutError::Disconnected)
                    .and_then(|()| {
                        answer.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    });
                let (is_error, text) = match answered {
                    Ok(answer) => answer,
                    Err(_) if Instant::now() >= deadline => {
                        let reason = budget.borrow_mut().overdue();
                        return Err(Exception::throw_message(&ctx, &reason));
                    }
                    Err(_) => {
                        return Err(Exception::throw_message(
                            &ctx,
                            "The server stopped the script.",
                        ));
                    }
                };
                if is_error {
                    return Err(Exception::throw_message(&ctx, &text));
                }
                Ok(text)
            },
        )?;
        raw.set(camel(name), function)?;
    }
    ctx.globals().set("__admin", raw)?;
    let sink = Rc::clone(logs);
    let log = Function::new(ctx.clone(), move |line: String| {
        let mut logs = sink.borrow_mut();
        if logs.len() < MAX_LOG_LINES {
            logs.push(line.chars().take(MAX_LOG_LINE).collect());
        }
    })?;
    ctx.globals().set("__log", log)?;
    ctx.eval::<(), _>(SETUP)
}

/// `site_describe` → `siteDescribe`, as Node's and Go's `[_-]([a-z])` replace does.
pub(super) fn camel(name: &str) -> String {
    let part = Regex::new("[_-]([a-z])").expect("valid regex");
    part.replace_all(name, |c: &regex::Captures<'_>| c[1].to_ascii_uppercase())
        .into_owned()
}

/// The first sentence of a tool description: its one-line summary.
fn summary(description: &str) -> String {
    let flat = description.split_whitespace().collect::<Vec<_>>().join(" ");
    let end = Regex::new(r"\.(\s|$)").expect("valid regex");
    match end.find(&flat) {
        Some(m) => flat[..=m.start()].to_string(),
        None => flat,
    }
}

/// A JSON schema property as a TypeScript type, one level deep.
fn ts_type(schema: &Value) -> String {
    if let Some(values) = schema.get("enum").and_then(Value::as_array) {
        return values
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join(" | ");
    }
    match schema.get("type").and_then(Value::as_str) {
        Some("string") => "string".into(),
        Some("integer" | "number") => "number".into(),
        Some("boolean") => "boolean".into(),
        Some("array") => format!("{}[]", ts_type(schema.get("items").unwrap_or(&Value::Null))),
        Some("object") => "Record<string, any>".into(),
        _ => "any".into(),
    }
}

/// `args: { page: string; table?: string }`, properties sorted as every stack sorts them.
fn signature(schema: &Value) -> String {
    let Some(properties) = schema.get("properties").and_then(Value::as_object) else {
        return "args?: Record<string, any>".into();
    };
    if properties.is_empty() {
        return "args?: Record<string, any>".into();
    }
    let required: Vec<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut keys: Vec<&String> = properties.keys().collect();
    keys.sort();
    let fields: Vec<String> = keys
        .into_iter()
        .map(|key| {
            let optional = if required.contains(&key.as_str()) {
                ""
            } else {
                "?"
            };
            format!("{key}{optional}: {}", ts_type(&properties[key]))
        })
        .collect();
    let optional = if required.is_empty() { "?" } else { "" };
    format!("args{optional}: {{ {} }}", fields.join("; "))
}

/// The `declare const admin` block the run description carries: one typed function per tool.
fn declaration(tools: &[Value]) -> String {
    let lines: Vec<String> = tools
        .iter()
        .map(|tool| {
            format!(
                "  /** {} */\n  {}({}): any;",
                summary(tool["description"].as_str().unwrap_or_default()),
                camel(tool["name"].as_str().unwrap_or_default()),
                signature(&tool["inputSchema"])
            )
        })
        .collect();
    format!(
        "declare const admin: {{\n{}\n}};\ndeclare const console: {{ log(...v: any[]): void }};",
        lines.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::{camel, declaration, summary};
    use serde_json::json;

    #[test]
    fn names_turn_camel_case_like_node_and_go() {
        assert_eq!(camel("site_describe"), "siteDescribe");
        assert_eq!(camel("save-page"), "savePage");
        assert_eq!(camel("query"), "query");
    }

    #[test]
    fn a_summary_is_the_first_sentence() {
        assert_eq!(summary("Save a page. Long text."), "Save a page.");
        assert_eq!(
            summary("Read rows of a table found by search(). A row"),
            "Read rows of a table found by search()."
        );
    }

    #[test]
    fn the_declaration_is_typed_from_the_schemas() {
        let text = declaration(&[json!({
            "name": "save_page",
            "description": "Save a page. Long text.",
            "inputSchema": { "type": "object", "properties": { "id": { "type": "integer" }, "dir": { "type": "string", "enum": ["asc", "desc"] } }, "required": ["id"] },
        })]);
        assert!(text.contains("  /** Save a page. */\n  savePage(args: { dir?: \"asc\" | \"desc\"; id: number }): any;"));
    }
}
