package mcp

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"regexp"
	"slices"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/MoeForge/moejs"
	"github.com/MoeForge/moejs/engine"
	"go.laravel.com/web"
)

// Codemode turns on the experimental run tool: the agent sends the body of a
// JavaScript function, and the script calls the other tools as
// admin.search(args), admin.query(args), admin.execute(args) (and each host
// Tool by its camelCase name) in a fresh moejs sandbox, behind the same auth
// and refusals as a direct call. The sandbox has no network, files or
// timers, and its heap is capped by MemoryBytes.
//
// Experimental: the tool's name, arguments and answer may change in a minor.
type Codemode struct {
	// Timeout is a script's wall time; default 20s. A tool call still running at the
	// deadline is left behind: the script stops, and the request context the tool
	// was given is cancelled, so a tool that writes must honor r.Context().
	Timeout time.Duration
	// MaxCalls is how many tool calls one script may make; default 500.
	MaxCalls int
	// MemoryBytes caps what one script's heap may keep and allocate; default
	// 64 MiB. A script past it is interrupted, and cannot catch that; a single
	// builtin call that would pass it ("x".repeat(n), new Array(n)) throws a
	// RangeError the script can catch instead.
	MemoryBytes uint64
	// MaxResultBytes caps the JSON a script returns on a server with Ops
	// (without them run answers as the other stacks do); default 64 KiB. A
	// bigger result answers {truncated, bytes, head, hint}: head is its
	// first MaxResultBytes, so an agent that listed too much learns to
	// project, slice or sum in the script instead.
	MaxResultBytes int
}

// Log lines kept per run, and characters per line: a runaway loop cannot flood the answer.
const (
	maxLogLines = 200
	maxLogLine  = 2000
)

func (c *Codemode) maxResult() int {
	if c.MaxResultBytes > 0 {
		return c.MaxResultBytes
	}

	return 64 << 10
}

// capped is a script's result within maxResult.
func (c *Codemode) capped(value any) any {
	raw, ok := value.(json.RawMessage)
	limit := c.maxResult()
	if !ok || len(raw) <= limit {
		return value
	}
	cut := limit
	for cut > 0 && !utf8.RuneStart(raw[cut]) {
		cut--
	}

	return map[string]any{
		"truncated": true, "bytes": len(raw), "head": string(raw[:cut]),
		"hint": fmt.Sprintf("The result is over %d KiB. Return less: pick fields, slice the list, or count and sum in the script.", limit>>10),
	}
}

func (c *Codemode) timeout() time.Duration {
	if c.Timeout > 0 {
		return c.Timeout
	}

	return 20 * time.Second
}

func (c *Codemode) memoryBytes() uint64 {
	if c.MemoryBytes > 0 {
		return c.MemoryBytes
	}

	return 64 << 20
}

func (c *Codemode) maxCalls() int {
	if c.MaxCalls > 0 {
		return c.MaxCalls
	}

	return 500
}

var camelPart = regexp.MustCompile(`[_-]([a-z])`)

func camel(name string) string {
	return camelPart.ReplaceAllStringFunc(name, func(m string) string { return strings.ToUpper(m[1:]) })
}

var sentenceEnd = regexp.MustCompile(`\.(\s|$)`)

// summary is the first sentence of a tool description: its one-line summary.
func summary(description string) string {
	flat := strings.Join(strings.Fields(description), " ")
	if loc := sentenceEnd.FindStringIndex(flat); loc != nil {
		return flat[:loc[0]+1]
	}

	return flat
}

// tsType is a JSON schema property as a TypeScript type, one level deep.
func tsType(schema map[string]any) string {
	if schema == nil {
		return "any"
	}
	if values := enumValues(schema["enum"]); values != nil {
		parts := make([]string, len(values))
		for i, v := range values {
			parts[i] = jsonText(v)
		}

		return strings.Join(parts, " | ")
	}
	switch schema["type"] {
	case "string":
		return "string"
	case "integer", "number":
		return "number"
	case "boolean":
		return "boolean"
	case "array":
		return tsType(bag(schema["items"])) + "[]"
	case "object":
		return "Record<string, any>"
	}

	return "any"
}

// enumValues reads an enum written as []any or, idiomatically in Go, []string.
func enumValues(enum any) []any {
	switch values := enum.(type) {
	case []any:
		return values
	case []string:
		out := make([]any, len(values))
		for i, v := range values {
			out[i] = v
		}

		return out
	}

	return nil
}

// jsonText is v as JSON.stringify writes it: no HTML escaping.
func jsonText(v any) string {
	var buf bytes.Buffer
	encoder := json.NewEncoder(&buf)
	encoder.SetEscapeHTML(false)
	_ = encoder.Encode(v)

	return unescapeSeparators(strings.TrimSuffix(buf.String(), "\n"))
}

// unescapeSeparators writes U+2028 and U+2029 as themselves, as JSON.stringify and
// serde_json do: encoding/json escapes them even with SetEscapeHTML(false). An
// escape counts only after an even run of backslashes (`\\u2028` is text).
func unescapeSeparators(text string) string {
	if !strings.Contains(text, `\u202`) {
		return text
	}
	var out strings.Builder
	slashes := 0
	for i := 0; i < len(text); i++ {
		if slashes%2 == 0 && strings.HasPrefix(text[i:], `\u202`) && i+6 <= len(text) && (text[i+5] == '8' || text[i+5] == '9') {
			out.WriteRune(rune(0x2020 + int(text[i+5]-'0')))
			i += 5
			slashes = 0

			continue
		}
		if text[i] == '\\' {
			slashes++
		} else {
			slashes = 0
		}
		out.WriteByte(text[i])
	}

	return out.String()
}

// signature is `args: { page: string; table?: string }` from an input schema,
// its properties in order.
func signature(schema map[string]any, order []string) string {
	properties := bag(schema["properties"])
	var required []string
	switch list := schema["required"].(type) {
	case []string:
		required = list
	case []any:
		for _, v := range list {
			if s, ok := v.(string); ok {
				required = append(required, s)
			}
		}
	}
	if len(properties) == 0 {
		return "args?: Record<string, any>"
	}
	fields := []string{}
	for _, key := range order {
		if _, ok := properties[key]; !ok {
			continue
		}
		optional := "?"
		if slices.Contains(required, key) {
			optional = ""
		}
		fields = append(fields, fmt.Sprintf("%s%s: %s", key, optional, tsType(bag(properties[key]))))
	}
	optional := ""
	if len(required) == 0 {
		optional = "?"
	}

	return fmt.Sprintf("args%s: { %s }", optional, strings.Join(fields, "; "))
}

// declaration is the `declare const admin` block the run description carries.
func declaration(tools []map[string]any) string {
	lines := []string{}
	for _, tool := range tools {
		name, _ := tool["name"].(string)
		description, _ := tool["description"].(string)
		schema := bag(tool["inputSchema"])
		lines = append(lines, fmt.Sprintf("  /** %s */\n  %s(%s): any;", summary(description), camel(name), signature(schema, propertyOrder(schema))))
	}

	return "declare const admin: {\n" + strings.Join(lines, "\n") + "\n};\ndeclare const console: { log(...v: any[]): void };"
}

// propertyOrder is the schema's property names, sorted: every stack lists
// them so, whatever order its schema literal keeps.
func propertyOrder(schema map[string]any) []string {
	keys := make([]string, 0, len(bag(schema["properties"])))
	for key := range bag(schema["properties"]) {
		keys = append(keys, key)
	}
	slices.Sort(keys)

	return keys
}

func (c *Codemode) describe(tools []map[string]any, reg *registry, readOnly bool) string {
	if len(tools) == 0 && reg != nil && len(reg.visible(readOnly)) > 0 {
		return opsOnlyDescription(c, reg, readOnly)
	}

	return fmt.Sprintf("Experimental. Run JavaScript (ES2020 syntax, synchronous) against this admin panel, for work that takes many calls: loops, bulk edits, reading many rows. "+
		"The tools are functions on `admin` taking the tool's arguments and returning its answer; a refusal throws an Error whose message is the tool's JSON answer ({message, errors?}). "+
		"`return` a value to get it back; console.log lines come back too. Fresh sandbox each run, no network or files, and no transaction: each call takes effect as it returns, "+
		"so when the script stops on an error the earlier calls stay done (the error names how many ran; read the data before retrying). %gs and %d calls at most.\n\n%s\n",
		c.timeout().Seconds(), c.maxCalls(), declaration(tools)) + registryGuide(reg, readOnly, c.maxResult(), false)
}

// opsOnlyDescription is run's description on a server whose script has
// operations and no panel tools: no empty admin object to explain.
func opsOnlyDescription(c *Codemode, reg *registry, readOnly bool) string {
	return fmt.Sprintf("Run JavaScript (ES2020 syntax, synchronous) that calls this server's operations by path, for any work: one call or many, loops, bulk edits, reading many rows. "+
		"`return` a value to get it back; console.log lines come back too. A refusal throws an Error whose message is the operation's JSON answer ({message, errors?}). "+
		"Fresh sandbox each run, no network or files, and no transaction: each call takes effect as it returns, "+
		"so when the script stops on an error the earlier calls stay done (the error names how many ran; read the data before retrying). %gs and %d calls at most.\n",
		c.timeout().Seconds(), c.maxCalls()) + registryGuide(reg, readOnly, c.maxResult(), true)
}

// registryGuide is the run description's part on the Ops: only with Ops, so
// a server without them describes run as every stack does.
func registryGuide(reg *registry, readOnly bool, maxResult int, opsOnly bool) string {
	if reg == nil || len(reg.visible(readOnly)) == 0 {
		return ""
	}
	roots := []string{}
	for _, root := range reg.roots(readOnly) {
		if len(reg.children(root, readOnly)) == 0 {
			continue
		}
		line := "- " + root
		if text := reg.levels[root]; text != "" {
			line += ": " + summary(text)
		}
		roots = append(roots, line)
	}

	lead := "\nBeside `admin`, the script has namespaces of operations, called by path:"
	if opsOnly {
		lead = "\nThe operations live in namespaces, called by path:"
	}

	return lead + " `blog.posts.list({ limit: 10 })` returns the answer, a refusal throws as above. " +
		"`describe(path)` returns one level as TypeScript text: `describe()` the namespaces, `describe(\"<namespace>\")` the namespaces and a line per operation under it, " +
		"`describe(\"<operation path>\")` one operation with its argument and answer types, `describe([\"<path>\", \"<path>\"])` several at once. Read the operations you will call before calling them; a wrong name throws with the names nearest it. " +
		fmt.Sprintf("A result over %d KiB comes back cut, as {truncated, bytes, head}: return only what you need.\n\n", maxResult>>10) +
		strings.Join(roots, "\n") + "\n\ndeclare function describe(path?: string | string[]): string;\n"
}

// entry is the run tool's entry in tools/list.
func (c *Codemode) entry(tools []map[string]any, reg *registry, readOnly bool) map[string]any {
	annotations := runAnnotations(tools)
	if reg != nil && slices.ContainsFunc(reg.visible(readOnly), func(op Op) bool { return op.writes }) {
		annotations = map[string]any{"readOnlyHint": false, "destructiveHint": true}
	}

	return map[string]any{
		"name": "run", "description": c.describe(tools, reg, readOnly),
		"inputSchema": map[string]any{
			"type": "object",
			"properties": map[string]any{
				"code": map[string]any{"type": "string", "description": "The body of a function: statements, ending with `return ...`."},
			},
			"required": []string{"code"},
		},
		"annotations": annotations,
	}
}

// runAnnotations: a script that may call only read tools reads too; otherwise run may change anything.
func runAnnotations(tools []map[string]any) map[string]any {
	for _, tool := range tools {
		if bag(tool["annotations"])["readOnlyHint"] != true {
			return map[string]any{"readOnlyHint": false, "destructiveHint": true}
		}
	}

	return map[string]any{"readOnlyHint": true}
}

// budget is one script's limits; running out interrupts the VM, which a
// script cannot catch.
type budget struct {
	calls, max int
	deadline   time.Time
	timeout    time.Duration
	stopped    string
	vm         *moejs.Runtime
}

// spend counts one call; past a limit it returns the interrupt a host function hands back.
func (b *budget) spend() error {
	if b.stopped == "" && b.calls >= b.max {
		b.stop(fmt.Sprintf("The script made more than %d calls.", b.max))
	}
	if b.stopped == "" && time.Now().After(b.deadline) {
		b.stop(fmt.Sprintf("The script ran past %gs.", b.timeout.Seconds()))
	}
	if b.stopped != "" {
		return &moejs.InterruptedError{Value: b.stopped}
	}
	b.calls++

	return nil
}

// hostPanic carries a tool's panic out of the engine, which recovers host panics.
type hostPanic struct{ value any }

// wait runs one tool call, or stops the script once the clock runs out first.
func (b *budget) wait(call func() map[string]any) (map[string]any, error) {
	type outcome struct {
		answer   map[string]any
		panicked any
	}
	answered := make(chan outcome, 1)
	go func() {
		defer func() {
			if p := recover(); p != nil {
				answered <- outcome{panicked: p}
			}
		}()
		answered <- outcome{answer: call()}
	}()
	late := time.NewTimer(time.Until(b.deadline))
	defer late.Stop()
	select {
	case got := <-answered:
		if got.panicked != nil {
			return nil, &moejs.InterruptedError{Value: hostPanic{got.panicked}}
		}

		return got.answer, nil
	case <-late.C:
		b.stop(fmt.Sprintf("The script ran past %gs while its last call was still running; that call may still complete.", b.timeout.Seconds()))

		return nil, &moejs.InterruptedError{Value: b.stopped}
	}
}

func (b *budget) stop(reason string) {
	b.stopped = reason
	b.vm.Interrupt(reason)
}

// toolAnswer is one tool's answer as the agent would get it.
type toolAnswer func(r *web.Request, name string, args map[string]any) map[string]any

// scriptOps is the registry as one script sees it: its operations at their
// paths, describe, and a call answered as a tool's.
type scriptOps struct {
	reg  *registry
	call toolAnswer
}

// run executes one script: the tools are tools, answered through call.
func (c *Codemode) run(r *web.Request, code string, tools []map[string]any, call toolAnswer, ops *scriptOps) map[string]any {
	vm := moejs.NewRuntime(moejs.Options{MemoryLimit: int64(c.memoryBytes())})
	b := &budget{max: c.maxCalls(), timeout: c.timeout(), deadline: time.Now().Add(c.timeout()), vm: vm}
	ctx, cancel := context.WithDeadline(r.Context(), b.deadline)
	defer cancel()
	r = r.WithContext(ctx)
	timer := time.AfterFunc(c.timeout(), func() { vm.Interrupt("timeout") })
	defer timer.Stop()
	logs := []string{}
	value, err := c.script(vm, r, code, tools, call, ops, b, &logs)
	var interrupted *moejs.InterruptedError
	if errors.As(err, &interrupted) {
		if p, ok := interrupted.Value.(hostPanic); ok {
			panic(p.value)
		}
		if errors.Is(err, moejs.ErrMemoryLimit) && b.stopped == "" {
			b.stopped = fmt.Sprintf("The script used more than %d MiB.", c.memoryBytes()>>20)
		}
	}
	var internal *moejs.InternalError
	if errors.As(err, &internal) {
		panic(internal.Value)
	}
	if b.stopped != "" && err == nil {
		err = errors.New(b.stopped)
	}
	if err != nil {
		reason := b.stopped
		if reason == "" {
			reason = scriptMessage(vm, err)
		}
		plural := "s"
		if b.calls == 1 {
			plural = ""
		}

		return codeAnswer(runFailure{
			Message: fmt.Sprintf("The script stopped after %d call%s: %s", b.calls, plural, reason),
			Logs:    logs, Calls: b.calls,
		}, true)
	}

	if ops != nil && ops.reg != nil && len(ops.reg.ops) > 0 { // only with Ops: without them run answers as every stack does
		value = c.capped(value)
	}

	return codeAnswer(runResult{Result: value, Logs: logs, Calls: b.calls}, false)
}

// hostCall is a native function that runs one call against the budget: its
// first argument is the JSON arguments, the answer comes back as JSON text.
func hostCall(r *web.Request, b *budget, answer func(r *web.Request, args map[string]any) map[string]any) moejs.NativeFunc {
	return func(realm *moejs.Realm, _ moejs.Value, in []moejs.Value) (moejs.Value, error) {
		if err := b.spend(); err != nil {
			return moejs.Undefined(), err
		}
		args := map[string]any{}
		if text := moejs.Arg(in, 0); !text.IsUndefined() {
			_ = json.Unmarshal([]byte(text.String()), &args)
		}
		got, err := b.wait(func() map[string]any { return answer(r, args) })
		if err != nil {
			return moejs.Undefined(), err
		}
		text := answerText(got)
		if got["isError"] == true {
			// The intrinsic Error, whatever the script did to the global.
			return moejs.Undefined(), realm.Throw(engine.ObjectValue(realm.NewError(engine.KindError, "%s", text)))
		}

		return moejs.String(text), nil
	}
}

func (c *Codemode) script(vm *moejs.Runtime, r *web.Request, code string, tools []map[string]any, call toolAnswer, ops *scriptOps, b *budget, logs *[]string) (any, error) {
	raw := map[string]any{}
	for _, tool := range tools {
		name, _ := tool["name"].(string)
		raw[camel(name)] = hostCall(r, b, func(r *web.Request, args map[string]any) map[string]any { return call(r, name, args) })
	}
	if err := vm.SetGlobal("__admin", raw); err != nil {
		return nil, err
	}
	if err := c.registryGlobals(vm, r, tools, ops, b); err != nil {
		return nil, err
	}
	if err := vm.SetGlobal("__log", moejs.NativeFunc(func(_ *moejs.Realm, _ moejs.Value, in []moejs.Value) (moejs.Value, error) {
		if len(*logs) < maxLogLines {
			*logs = append(*logs, truncate(moejs.Arg(in, 0).String(), maxLogLine))
		}

		return moejs.Undefined(), nil
	})); err != nil {
		return nil, err
	}
	setup, err := moejs.CompileScript("setup.js", codemodeSetup+";\n"+registrySetup)
	if err != nil {
		return nil, err
	}
	if _, err := vm.RunScript(setup); err != nil {
		return nil, err
	}
	script, err := moejs.CompileScript("run.js", "JSON.stringify((function () {\n"+code+"\n})() ?? null)")
	if err != nil {
		return nil, err
	}
	result, err := vm.RunScript(script)
	if err != nil {
		return nil, err
	}
	if !result.IsString() || !json.Valid([]byte(result.String())) {
		return nil, nil
	}

	return json.RawMessage(result.String()), nil
}

// codemodeSetup wraps the raw host functions: arguments go in as JSON, the
// answer comes back parsed, and console.log prints like Node's runtime.
const codemodeSetup = `(() => {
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
})()`

// registryGlobals hands the script the operations it may call (by path,
// as one JSON list), the native call and describe.
func (c *Codemode) registryGlobals(vm *moejs.Runtime, r *web.Request, tools []map[string]any, ops *scriptOps, b *budget) error {
	paths := []string{}
	if ops != nil && ops.reg != nil {
		for _, op := range ops.reg.visible(readOnly(r)) {
			paths = append(paths, op.Path)
		}
	}
	listed, _ := json.Marshal(paths)
	globals := map[string]any{
		"__opPaths": string(listed),
		"__op": moejs.NativeFunc(func(realm *moejs.Realm, this moejs.Value, in []moejs.Value) (moejs.Value, error) {
			path := moejs.Arg(in, 0).String()
			return hostCall(r, b, func(r *web.Request, args map[string]any) map[string]any {
				return ops.call(r, path, args)
			})(realm, this, in[1:])
		}),
		"__describe": moejs.NativeFunc(func(realm *moejs.Realm, _ moejs.Value, in []moejs.Value) (moejs.Value, error) {
			path := ""
			if arg := moejs.Arg(in, 0); !arg.IsUndefined() && !arg.IsNull() {
				path = arg.String()
			}
			if ops == nil || ops.reg == nil {
				return moejs.String(""), nil
			}
			if path == "admin" && len(tools) > 0 { // the panel's tools, as the run description declares them
				return moejs.String(declaration(tools) + "\n"), nil
			}
			text, err := ops.reg.describe(path, readOnly(r))
			if err != nil {
				return moejs.Undefined(), realm.Throw(engine.ObjectValue(realm.NewError(engine.KindError, "%s", err.Error())))
			}
			if path == "" && len(tools) > 0 {
				text = "// describe(\"admin\"): the panel's tools.\n" + text
			}

			return moejs.String(text), nil
		}),
		"__unknown": moejs.NativeFunc(func(_ *moejs.Realm, _ moejs.Value, in []moejs.Value) (moejs.Value, error) {
			if ops == nil || ops.reg == nil {
				return moejs.String(""), nil
			}

			return moejs.String(ops.reg.unknown(moejs.Arg(in, 0).String(), readOnly(r))), nil
		}),
	}
	for name, value := range globals {
		if err := vm.SetGlobal(name, value); err != nil {
			return err
		}
	}

	return nil
}

// registrySetup builds a frozen object per namespace from the operation
// paths; a name a namespace lacks throws with the nearest ones, and
// describe(path) prints a level.
const registrySetup = `(() => {
	const call = __op, describe = __describe, unknown = __unknown, paths = JSON.parse(__opPaths);
	if (paths.length === 0) { delete globalThis.__op; delete globalThis.__describe; delete globalThis.__unknown; delete globalThis.__opPaths; return; }
	const tree = Object.create(null);
	for (const path of paths) {
		const parts = path.split(".");
		let node = tree;
		for (const part of parts.slice(0, -1)) node = node[part] ??= Object.create(null);
		const name = parts[parts.length - 1];
		node[name] = (args) => {
			if (args !== undefined && (args === null || typeof args !== "object" || Array.isArray(args))) throw new TypeError(path + "() takes an object of arguments.");
			return JSON.parse(call(path, args === undefined ? undefined : JSON.stringify(args)));
		};
	}
	const seal = (node, prefix) => {
		for (const key of Object.keys(node)) if (typeof node[key] === "object") node[key] = seal(node[key], prefix + key + ".");
		return new Proxy(Object.freeze(node), {
			get(target, key) {
				if (typeof key !== "string" || key in target || key === "then" || key === "toJSON") return target[key];
				throw new Error(unknown(prefix + key));
			},
		});
	};
	for (const root of Object.keys(tree)) globalThis[root] = seal(tree[root], root + ".");
	globalThis.describe = (path) => describe(path === undefined ? undefined : String(path));
	delete globalThis.__op; delete globalThis.__describe; delete globalThis.__unknown; delete globalThis.__opPaths;
})()`

func answerText(answer map[string]any) string {
	content, _ := answer["content"].([]any)
	if len(content) == 0 {
		return "null"
	}
	text, _ := bag(content[0])["text"].(string)

	return text
}

// runResult and runFailure keep Node's key order: the answer reads the same in every stack.
type runResult struct {
	Result any      `json:"result"`
	Logs   []string `json:"logs"`
	Calls  int      `json:"calls"`
}

type runFailure struct {
	Message string   `json:"message"`
	Logs    []string `json:"logs"`
	Calls   int      `json:"calls"`
}

// runRefusal is a run call refused before any script ran.
type runRefusal struct {
	Message string `json:"message"`
}

// codeAnswer is a tool answer whose text is body as JSON.stringify writes it: no HTML escaping.
func codeAnswer(body any, isError bool) map[string]any {
	out := map[string]any{"content": []any{map[string]any{"type": "text", "text": jsonText(body)}}}
	if isError {
		out["isError"] = true
	}

	return out
}

// scriptMessage is what a failed script says: "TypeError: …" or a plain Error's message.
func scriptMessage(vm *moejs.Runtime, err error) string {
	var interrupted *moejs.InterruptedError
	if errors.As(err, &interrupted) {
		return "The script ran out of time."
	}
	var syntax *moejs.SyntaxError
	if errors.As(err, &syntax) {
		return "SyntaxError: " + syntax.Message
	}
	var exception *moejs.Exception
	if !errors.As(err, &exception) {
		return err.Error()
	}
	v := exception.Value
	if !v.IsObject() {
		return v.String()
	}
	name, _ := vm.Get(v, "name")
	message, _ := vm.Get(v, "message")
	if message.IsUndefined() {
		return v.String()
	}
	if !name.IsUndefined() && name.String() != "Error" {
		return name.String() + ": " + message.String()
	}

	return message.String()
}

func truncate(s string, n int) string {
	if r := []rune(s); len(r) > n {
		return string(r[:n])
	}

	return s
}
