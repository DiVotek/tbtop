package mcp

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"regexp"
	"runtime"
	"runtime/metrics"
	"slices"
	"strings"
	"sync/atomic"
	"time"

	"github.com/dop251/goja"
	"go.laravel.com/web"
)

// Codemode turns on the experimental run tool: the agent sends the body of a
// JavaScript function, and the script calls the other tools as
// admin.search(args), admin.query(args), admin.execute(args) (and each host
// Tool by its camelCase name) in a fresh goja sandbox, behind the same auth
// and refusals as a direct call. The sandbox has no network, files or
// timers. goja has no heap of its own, so MemoryBytes guards the process
// heap instead: a script that grows it past the limit is interrupted.
//
// Experimental: the tool's name, arguments and answer may change in a minor.
type Codemode struct {
	// Timeout is a script's wall time; default 20s. A tool call still running at the
	// deadline is left behind: the script stops, and the request context the tool
	// was given is cancelled, so a tool that writes must honor r.Context().
	Timeout time.Duration
	// MaxCalls is how many tool calls one script may make; default 500.
	MaxCalls int
	// MemoryBytes is how far the process heap may grow while a script runs
	// before it is interrupted; default 64 MiB. goja has no heap of its own,
	// so this is a heuristic guard sampled every 20ms, not a hard cap: it
	// reads the whole process heap, so heavy concurrent load counts too, and
	// a script can overshoot it between two samples. One builtin call (a huge
	// "x".repeat(n), new Array(n), a big JSON.parse) allocates in a single step
	// the guard cannot interrupt, so it stops runaway loops of a trusted agent
	// (one acting with its user's rights), not a hostile script. Raise it for a
	// busy server rather than turning it off; for a hard heap cap use the Node
	// or Rust runtime, whose QuickJS heap is bounded.
	MemoryBytes uint64
}

// Log lines kept per run, and characters per line: a runaway loop cannot flood the answer.
const (
	maxLogLines = 200
	maxLogLine  = 2000
)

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

func heapBytes() uint64 {
	sample := []metrics.Sample{{Name: "/memory/classes/heap/objects:bytes"}}
	metrics.Read(sample)
	if sample[0].Value.Kind() != metrics.KindUint64 {
		return 0
	}

	return sample[0].Value.Uint64()
}

// guardMemory interrupts vm once the heap grows past limit from where it
// started; the returned stop ends the watch. A reading over the limit is
// checked again after a collection (at most once a second), so garbage not
// yet swept does not stop a script.
func guardMemory(vm *goja.Runtime, limit uint64, tripped *atomic.Bool) (stop func()) {
	done := make(chan struct{})
	start := heapBytes()
	over := func() bool { heap := heapBytes(); return heap > start && heap-start > limit }
	go func() {
		ticker := time.NewTicker(20 * time.Millisecond)
		defer ticker.Stop()
		var collected time.Time
		for {
			select {
			case <-done:
				return
			case <-ticker.C:
				if !over() {
					continue
				}
				if time.Since(collected) >= time.Second {
					runtime.GC()
					collected = time.Now()
					if !over() {
						continue
					}
				}
				tripped.Store(true)
				vm.Interrupt("memory")

				return
			}
		}
	}()

	return func() { close(done) }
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

func (c *Codemode) describe(tools []map[string]any) string {
	return fmt.Sprintf("Experimental. Run JavaScript (ES2020 syntax, synchronous) against this admin panel, for work that takes many calls: loops, bulk edits, reading many rows. "+
		"The tools are functions on `admin` taking the tool's arguments and returning its answer; a refusal throws an Error whose message is the tool's JSON answer ({message, errors?}). "+
		"`return` a value to get it back; console.log lines come back too. Fresh sandbox each run, no network or files, and no transaction: each call takes effect as it returns, "+
		"so when the script stops on an error the earlier calls stay done (the error names how many ran; read the data before retrying). %gs and %d calls at most.\n\n%s\n",
		c.timeout().Seconds(), c.maxCalls(), declaration(tools))
}

// entry is the run tool's entry in tools/list.
func (c *Codemode) entry(tools []map[string]any) map[string]any {
	return map[string]any{
		"name": "run", "description": c.describe(tools),
		"inputSchema": map[string]any{
			"type": "object",
			"properties": map[string]any{
				"code": map[string]any{"type": "string", "description": "The body of a function: statements, ending with `return ...`."},
			},
			"required": []string{"code"},
		},
		"annotations": runAnnotations(tools),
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
	vm         *goja.Runtime
}

func (b *budget) spend() {
	if b.stopped == "" && b.calls >= b.max {
		b.stop(fmt.Sprintf("The script made more than %d calls.", b.max))
	}
	if b.stopped == "" && time.Now().After(b.deadline) {
		b.stop(fmt.Sprintf("The script ran past %gs.", b.timeout.Seconds()))
	}
	if b.stopped != "" {
		panic(b.vm.ToValue(b.stopped))
	}
	b.calls++
}

// wait runs one tool call, or stops the script once the clock runs out first: a tool
// that never answers must not hold the request past the deadline (the call itself
// runs on, unseen).
func (b *budget) wait(call func() map[string]any) map[string]any {
	type outcome struct {
		answer   map[string]any
		panicked any
	}
	answered := make(chan outcome, 1)
	go func() {
		// A panic goes back to the request goroutine, where it would have been raised anyway.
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
			panic(got.panicked)
		}

		return got.answer
	case <-late.C:
		b.stop(fmt.Sprintf("The script ran past %gs while its last call was still running; that call may still complete.", b.timeout.Seconds()))
		panic(b.vm.ToValue(b.stopped))
	}
}

func (b *budget) stop(reason string) {
	b.stopped = reason
	b.vm.Interrupt(reason)
}

// toolAnswer is one tool's answer as the agent would get it.
type toolAnswer func(r *web.Request, name string, args map[string]any) map[string]any

// run executes one script: the tools are tools, answered through call.
func (c *Codemode) run(r *web.Request, code string, tools []map[string]any, call toolAnswer) map[string]any {
	vm := goja.New()
	vm.SetMaxCallStackSize(1024)
	b := &budget{max: c.maxCalls(), timeout: c.timeout(), deadline: time.Now().Add(c.timeout()), vm: vm}
	// Tools see the script's deadline: one still running past it is cancelled through
	// r.Context() rather than writing on after the answer.
	ctx, cancel := context.WithDeadline(r.Context(), b.deadline)
	defer cancel()
	r = r.WithContext(ctx)
	timer := time.AfterFunc(c.timeout(), func() { vm.Interrupt("timeout") })
	defer timer.Stop()
	var tripped atomic.Bool
	defer guardMemory(vm, c.memoryBytes(), &tripped)()
	logs := []string{}
	value, err := c.script(vm, r, code, tools, call, b, &logs)
	if tripped.Load() && b.stopped == "" {
		b.stopped = fmt.Sprintf("The server's heap grew by more than %d MiB while the script ran.", c.memoryBytes()>>20)
	}
	if b.stopped != "" && err == nil {
		err = errors.New(b.stopped)
	}
	if err != nil {
		reason := b.stopped
		if reason == "" {
			reason = scriptMessage(err)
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

	return codeAnswer(runResult{Result: value, Logs: logs, Calls: b.calls}, false)
}

func (c *Codemode) script(vm *goja.Runtime, r *web.Request, code string, tools []map[string]any, call toolAnswer, b *budget, logs *[]string) (any, error) {
	// The intrinsic Error, taken before the script can replace the global.
	errorCtor := vm.Get("Error")
	raw := vm.NewObject()
	for _, tool := range tools {
		name, _ := tool["name"].(string)
		_ = raw.Set(camel(name), func(fc goja.FunctionCall) goja.Value {
			b.spend()
			args := map[string]any{}
			if text := fc.Argument(0); !goja.IsUndefined(text) {
				_ = json.Unmarshal([]byte(text.String()), &args)
			}
			answer := b.wait(func() map[string]any { return call(r, name, args) })
			text := answerText(answer)
			if answer["isError"] == true {
				refused, _ := vm.New(errorCtor, vm.ToValue(text))
				panic(refused)
			}

			return vm.ToValue(text)
		})
	}
	_ = vm.Set("__admin", raw)
	_ = vm.Set("__log", func(line string) {
		if len(*logs) < maxLogLines {
			*logs = append(*logs, truncate(line, maxLogLine))
		}
	})
	if _, err := vm.RunString(codemodeSetup); err != nil {
		return nil, err
	}
	result, err := vm.RunScript("run.js", "JSON.stringify((function () {\n"+code+"\n})() ?? null)")
	if err != nil {
		return nil, err
	}
	// The script's own JSON, kept as written: its key order survives.
	if goja.IsUndefined(result) || !json.Valid([]byte(result.String())) {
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
func scriptMessage(err error) string {
	var interrupted *goja.InterruptedError
	if errors.As(err, &interrupted) {
		return "The script ran out of time."
	}
	var exception *goja.Exception
	if !errors.As(err, &exception) {
		return err.Error()
	}
	obj, ok := exception.Value().(*goja.Object)
	if !ok {
		return exception.Value().String()
	}
	name, message := obj.Get("name"), obj.Get("message")
	if message == nil || goja.IsUndefined(message) {
		return obj.String()
	}
	if name != nil && !goja.IsUndefined(name) && name.String() != "Error" {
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
