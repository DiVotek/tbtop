//! The panel tools: `search`, `query` and `execute`, each opening a page as the agent's
//! user behind its gates, then answering what the page's own endpoints would.

use std::sync::Arc;

use serde_json::{Map, Value, json};

use crate::dsl::{ActionBuilder, AuthUser, FormBuilder, Need};
use crate::error::AdminError;
use crate::server::actions::{self, ActionPayload};
use crate::server::admin::TabletopAdmin;
use crate::server::context::{PanelRequest, ResolvedPage};
use crate::server::forms;
use crate::server::panel::Page;
use crate::server::signing::UrlSigner;
use crate::server::tables::bulk::Bulk;

use super::rpc::object;
use super::surface::{self, Surface};
use super::{McpConfig, McpRequest, ToolError, ToolResult, agent_err, files, table_args};

/// One MCP request's caller: the panel, the user, and what they may do.
pub(crate) struct Call<'a> {
    pub admin: Arc<TabletopAdmin>,
    pub config: &'a McpConfig,
    pub user: AuthUser,
    pub signer: Option<UrlSigner>,
    pub read_only: bool,
    pub request: McpRequest,
}

impl Call<'_> {
    /// Whether upload fields take `{url}` for this server.
    pub fn files(&self) -> bool {
        self.config.fetch_remote.is_some()
    }

    /// The pages an agent may see: never public ones (login, reset) nor `mcp() == false`.
    fn pages(&self) -> impl Iterator<Item = &Arc<dyn Page>> {
        self.admin
            .registered_pages()
            .iter()
            .filter(|p| !p.is_public() && p.mcp())
    }

    fn page(&self, id: &str) -> ToolResult<Arc<dyn Page>> {
        self.pages()
            .find(|p| page_id(p.as_ref()) == id)
            .cloned()
            .ok_or_else(|| agent_err!("Unknown page \"{id}\". Call search() to list pages."))
    }

    /// The page `id` built with `params` behind its `can_view`: the first step of every tool.
    pub async fn open(&self, id: &str, params: Option<&Value>) -> ToolResult<ResolvedPage> {
        let page = self.page(id)?;
        let values = route_params(page.as_ref(), &object(params))?;
        let path = self.admin.url(&fill_path(page.path(), &values));
        let req = PanelRequest::for_agent(
            Arc::clone(&self.admin),
            self.user.clone(),
            self.signer.clone(),
            path,
        );
        Ok(ResolvedPage::resolve(req, page, &values).await?)
    }
}

/// A page's id: its path.
pub(crate) fn page_id(page: &dyn Page) -> &str {
    page.path().trim_matches('/')
}

fn param_names(path: &str) -> Vec<String> {
    path.split('/')
        .filter_map(|seg| seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')))
        .map(String::from)
        .collect()
}

/// A route param or an id as text: a string, or an integer.
pub(crate) fn scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// The page's own params out of `params`; a missing or empty one is an agent error.
fn route_params(page: &dyn Page, params: &Map<String, Value>) -> ToolResult<Vec<(String, String)>> {
    let names = param_names(page.path());
    let mut out = Vec::new();
    for name in &names {
        match params.get(name).and_then(scalar_text) {
            Some(value) if !value.is_empty() => out.push((name.clone(), value)),
            _ => {
                return Err(agent_err!(
                    "Page \"{}\" needs params: {}.",
                    page_id(page),
                    names.join(", ")
                ));
            }
        }
    }
    Ok(out)
}

fn fill_path(path: &str, params: &[(String, String)]) -> String {
    path.trim_matches('/')
        .split('/')
        .map(|seg| {
            let Some(name) = seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
                return seg.to_string();
            };
            let value = params
                .iter()
                .find(|(k, _)| k == name)
                .map_or("", |(_, v)| v);
            value
                .bytes()
                .map(|b| match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                        char::from(b).to_string()
                    }
                    _ => format!("%{b:02X}"),
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("/")
}

pub(crate) async fn search(call: &Call<'_>, args: &Map<String, Value>) -> ToolResult {
    if let Some(id) = args.get("page").and_then(Value::as_str) {
        let page = call.open(id, args.get("params")).await?;
        let with_values = args.get("values") == Some(&Value::Bool(true));
        let surface = Surface::of(call, &page).describe(with_values)?;
        let mut out = Map::new();
        out.insert("page".into(), json!(page_id(page.page.as_ref())));
        out.insert("title".into(), json!(page.page.title()));
        out.extend(surface);
        return Ok(Value::Object(out));
    }
    let mut pages = Vec::new();
    for page in call.pages() {
        if let Some(entry) = listed(call, page).await {
            pages.push(entry);
        }
    }
    Ok(json!({ "pages": pages }))
}

/// A page in the bare listing: with params it is listed as is (its gate runs when opened); a
/// page the user may not open is left out, one that fails to build is listed with an error.
async fn listed(call: &Call<'_>, page: &Arc<dyn Page>) -> Option<Value> {
    let id = page_id(page.as_ref());
    let params = param_names(page.path());
    if !params.is_empty() {
        return Some(json!({ "page": id, "title": page.title(), "params": params }));
    }
    let err = match call.open(id, None).await {
        Ok(resolved) => match Surface::of(call, &resolved).brief() {
            Ok(brief) => {
                let mut out = Map::new();
                out.insert("page".into(), json!(id));
                out.insert("title".into(), json!(page.title()));
                out.extend(brief);
                return Some(Value::Object(out));
            }
            Err(err) => err,
        },
        Err(err) => err,
    };
    match err {
        ToolError::Admin(err) if err.status_code() == 403 => None,
        ToolError::Admin(err) => {
            call.config.report_failure(&err);
            Some(
                json!({ "page": id, "error": "This page failed to build; see the application log." }),
            )
        }
        ToolError::Agent(message) => Some(json!({ "page": id, "error": message })),
    }
}

pub(crate) async fn query(call: &Call<'_>, args: &Map<String, Value>) -> ToolResult {
    let id = args.get("page").and_then(Value::as_str).unwrap_or_default();
    let page = call.open(id, args.get("params")).await?;
    let surface = Surface::of(call, &page);
    if let Some(options) = table_args::options_lookup(&surface, args).await? {
        return Ok(options);
    }
    let name = args.get("table").map(text_of).unwrap_or_default();
    let table = page
        .registry
        .table(&name)
        .ok_or_else(|| agent_err!("Table \"{name}\" has no query on this page."))?;
    let params = table_args::table_params(&surface, table, args)?;
    let rows = crate::server::tables::rows_page(&page, table, &params).await?;
    Ok(Value::Object(rows))
}

/// Text of a scalar as an agent sent it (`"12"` and `12` alike).
pub(crate) fn text_of(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

pub(crate) async fn execute(call: &Call<'_>, args: &Map<String, Value>) -> ToolResult {
    let id = args.get("id").map(text_of).unwrap_or_default();
    let (slug, name) = id.split_once(':').unwrap_or((id.as_str(), ""));
    let page = call.open(slug, args.get("params")).await?;
    let surface = Surface::of(call, &page);
    let (action, form) = surface.executable(name)?;
    let mut input = object(args.get("form"));
    if let Some(form) = &form {
        surface.assert_sendable(form, &input)?;
        files::fetch_into(&surface, form, &mut input).await?;
    }
    let effects = match action {
        None => {
            let form = form.ok_or_else(|| agent_err!("\"{id}\" is not executable here."))?;
            submit_form(&page, &form, &input).await?
        }
        Some(action) => run_action(&surface, &id, &action, form.as_ref(), input, args).await?,
    };
    let effects = match effects {
        Value::Array(list) => list.into_iter().map(|e| locate_effect(call, e)).collect(),
        other => vec![other],
    };
    Ok(json!({ "ok": true, "effects": effects }))
}

async fn submit_form(
    page: &ResolvedPage,
    form: &FormBuilder,
    input: &Map<String, Value>,
) -> Result<Value, AdminError> {
    let validated = forms::validated(page, form, input).await?;
    forms::run_handler(page, form, validated).await
}

async fn run_action(
    surface: &Surface<'_>,
    id: &str,
    action: &ActionBuilder,
    form: Option<&FormBuilder>,
    input: Map<String, Value>,
    args: &Map<String, Value>,
) -> ToolResult {
    assert_needs_sent(id, action.needs(), args)?;
    let row = match args.get("row") {
        Some(Value::Object(row)) if !row.is_empty() => Some(row.clone()),
        _ => None,
    };
    let selection = selection_keys(args.get("selection"));
    let bulk = surface.bulk_table_of(&action.name).map(|table| Bulk {
        table,
        all: false,
        query: None,
    });
    let payload = ActionPayload {
        form: input,
        row,
        selection,
        bulk,
        form_name: form.map(|f| f.name.clone()),
    };
    Ok(actions::run_payload(surface.page, &action.name, payload).await?)
}

/// Refuses a call that omits what the handler reads, so it never runs on a missing row or
/// selection and reports a false success.
fn assert_needs_sent(id: &str, needs: &[Need], args: &Map<String, Value>) -> ToolResult<()> {
    let has_form = matches!(args.get("form"), Some(Value::Object(_)));
    let row = match args.get("row") {
        Some(Value::Object(row)) => Some(row),
        _ => None,
    };
    let selection = match args.get("selection") {
        Some(Value::Array(list)) if !list.is_empty() => list.iter().all(is_row_key),
        _ => false,
    };
    let mut missing = Vec::new();
    let mut tips = Vec::new();
    for need in needs {
        let (given, tip) = match need {
            Need::Form => (has_form, "Pass form with the fields search() lists."),
            Need::Row => (row.is_some(), "Pass a row from query()."),
            Need::Selection => (
                selection,
                "Pass the `_key` of rows from query() as selection.",
            ),
        };
        if !given {
            missing.push(need.as_str());
            tips.push(tip);
        }
    }
    if !missing.is_empty() {
        return Err(agent_err!(
            "\"{id}\" needs {}. {}",
            missing.join(", "),
            tips.join(" ")
        ));
    }
    if needs.contains(&Need::Row)
        && let Some(row) = row
        && !row
            .get("_key")
            .or_else(|| row.get("id"))
            .is_some_and(is_row_key)
    {
        return Err(agent_err!(
            "\"{id}\" needs a row with its key \"_key\". Pass a row from query() unchanged."
        ));
    }
    Ok(())
}

fn is_row_key(key: &Value) -> bool {
    match key {
        Value::Number(n) => n.is_i64() || n.is_u64(),
        Value::String(s) => !s.is_empty(),
        _ => false,
    }
}

/// Row keys as the browser sends them: an integer string goes back to a number.
fn selection_keys(value: Option<&Value>) -> Vec<Value> {
    let Some(Value::Array(list)) = value else {
        return Vec::new();
    };
    list.iter()
        .map(|key| match key {
            Value::String(s) if is_canonical_int(s) => {
                s.parse::<i64>().map_or(key.clone(), Value::from)
            }
            _ => key.clone(),
        })
        .collect()
}

fn is_canonical_int(s: &str) -> bool {
    let digits = s.strip_prefix('-').unwrap_or(s);
    s == "0"
        || (!digits.is_empty()
            && !digits.starts_with('0')
            && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// A redirect effect with the page (and params) it opens, so the agent can search() it next.
fn locate_effect(call: &Call<'_>, mut effect: Value) -> Value {
    if effect.get("kind").and_then(Value::as_str) != Some("redirect") {
        return effect;
    }
    let Some(href) = effect.get("href").and_then(Value::as_str).map(String::from) else {
        return effect;
    };
    if let (Some(found), Value::Object(map)) = (locate(call, &href), &mut effect) {
        map.extend(found);
    }
    effect
}

/// The page and params a panel URL opens.
pub(crate) fn locate(call: &Call<'_>, href: &str) -> Option<Map<String, Value>> {
    let path = match url::Url::parse(href) {
        Ok(url) => url.path().to_string(),
        Err(_) => href
            .split(['?', '#'])
            .next()
            .unwrap_or_default()
            .to_string(),
    };
    let prefix = call.admin.prefix().trim_end_matches('/');
    let rest = if prefix.is_empty() {
        path.as_str()
    } else if path == prefix {
        ""
    } else {
        path.strip_prefix(&format!("{prefix}/"))?
    };
    let segments: Vec<&str> = rest
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    for page in call.pages() {
        let pattern: Vec<&str> = page_id(page.as_ref())
            .split('/')
            .filter(|s| !s.is_empty())
            .collect();
        if pattern.len() != segments.len() {
            continue;
        }
        let mut params = Map::new();
        let matched = pattern.iter().zip(&segments).all(|(want, got)| {
            match want.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                Some(name) => {
                    let value = percent_decode(got);
                    params.insert(name.to_string(), Value::String(value));
                    true
                }
                None => want == got,
            }
        });
        if matched {
            let mut out = Map::new();
            out.insert("page".into(), json!(page_id(page.as_ref())));
            if !params.is_empty() {
                out.insert("params".into(), Value::Object(params));
            }
            return Some(out);
        }
    }
    None
}

/// A path segment with its `%XX` escapes decoded (`+` stays: it is literal in a path).
fn percent_decode(segment: &str) -> String {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The three tools as `tools/list` describes them.
pub(crate) fn list() -> Vec<Value> {
    surface::tool_list()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_strings_become_numbers_in_a_selection() {
        let keys = selection_keys(Some(&json!(["12", "007", "-3", "a", 4, "0"])));
        assert_eq!(
            keys,
            vec![
                json!(12),
                json!("007"),
                json!(-3),
                json!("a"),
                json!(4),
                json!(0)
            ]
        );
    }

    #[test]
    fn a_call_missing_what_the_action_reads_is_refused() {
        let args = json!({ "row": { "title": "x" } });
        let args = args.as_object().unwrap();
        let missing = assert_needs_sent("posts:publish", &[Need::Selection], args);
        assert!(matches!(missing, Err(ToolError::Agent(m)) if m.contains("needs selection")));
        let keyless = assert_needs_sent("posts:publish", &[Need::Row], args);
        assert!(matches!(keyless, Err(ToolError::Agent(m)) if m.contains("\"_key\"")));
        let ok = json!({ "row": { "_key": 7 } });
        assert!(assert_needs_sent("posts:publish", &[Need::Row], ok.as_object().unwrap()).is_ok());
    }

    #[test]
    fn page_params_fill_the_path_encoded() {
        let params = vec![("post".to_string(), "a b/c".to_string())];
        assert_eq!(
            fill_path("posts/{post}/edit", &params),
            "posts/a%20b%2Fc/edit"
        );
    }
}
