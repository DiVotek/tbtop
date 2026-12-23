package mcp

import (
	"bytes"
	"encoding/json"
	"fmt"
	"reflect"
	"regexp"
	"slices"
	"sort"
	"strings"

	"github.com/DiVotek/tbtop/packages/go/admin/internal/agent"
	"go.laravel.com/web"
)

/* Operations are the run tool's registry: a package declares each one once
(a path such as "blog.posts.list", its input type and the function that does
the work) and the server serves it three ways, all from that one entry: a
function at its path in the run tool's sandbox, a level of describe(path),
and an HTTP route (POST /api/blog/posts/list). No MCP tool per operation:
the agent reads the levels it needs and writes code against them. */

// Op is one operation of the registry; Ops.Read and Ops.Write build it
// from a typed function, Ops.AddRead and Ops.AddWrite take one with a JSON
// schema. Whether it changes data is always said by which one adds it.
type Op struct {
	// Path names the operation: dot-separated lower camelCase segments, the
	// last one the function ("blog.posts.list"). The first segment is a
	// namespace of its own; "admin" and "describe" are the server's.
	Path string
	// Description says what the operation does; its first sentence is the
	// line describe prints for it.
	Description string
	// Fields are what a list operation's Where and Sort may name; describe
	// prints them.
	Fields Fields
	// Input is the arguments' JSON schema, for an operation added with
	// Ops.AddRead or Ops.AddWrite (from a tool's schema): describe prints it. Read and Write
	// take their input type instead.
	Input map[string]any
	// Call runs the operation as the authenticated user. Errors answer as
	// a Tool's do.
	Call func(r *web.Request, args map[string]any) (any, error)

	in, out reflect.Type
	writes  bool // it changes data: a read-only caller neither sees nor calls it
}

// Namespace describes one level of the registry for describe: "blog" or
// "blog.posts". A level without one still lists, with no line of its own.
type Namespace struct {
	Path, Description string
}

// newOp is an operation at path whose arguments decode into In and whose
// answer is Out.
func newOp[In, Out any](path, description string, writes bool, fn func(r *web.Request, in In) (Out, error)) Op {
	return Op{
		Path: path, Description: description, writes: writes,
		in: reflect.TypeFor[In](), out: reflect.TypeFor[Out](),
		Call: func(r *web.Request, args map[string]any) (any, error) {
			var in In
			if err := decodeArgs(path, args, &in); err != nil {
				return nil, err
			}
			var zero Out
			if err := checkFields(path, in, zero); err != nil {
				return nil, err
			}

			return fn(r, in)
		},
	}
}

// Returns sets the type of op's answer, for an operation added with
// Ops.AddRead or Ops.AddWrite: describe prints T as its answer's TypeScript
// type instead of any, so a script knows the keys it reads next. The answer
// itself is not checked against T; a host test that compares a real answer
// with T keeps the two together.
func (op *Op) Returns[T any]() *Op {
	op.out = reflect.TypeFor[T]()

	return op
}

// WithFields sets the fields op's Where and Sort may name.
func (op *Op) WithFields(fields Fields) *Op {
	op.Fields = fields

	return op
}

// argsRefusal is arguments the operation's type cannot take.
type argsRefusal struct{ message string }

func (e argsRefusal) Error() string        { return e.message }
func (e argsRefusal) AgentMessage() string { return e.message }

var _ agent.Message = argsRefusal{}

func decodeArgs(path string, args map[string]any, into any) error {
	raw, err := json.Marshal(args)
	if err != nil {
		return argsRefusal{fmt.Sprintf("%s: the arguments are not JSON: %v", path, err)}
	}
	decoder := json.NewDecoder(bytes.NewReader(raw))
	decoder.DisallowUnknownFields()
	if err := decoder.Decode(into); err != nil {
		keys := strings.Join(jsonKeys(reflect.TypeOf(into).Elem()), ", ")
		if name, ok := strings.CutPrefix(err.Error(), "json: unknown field "); ok {
			return argsRefusal{fmt.Sprintf("%s takes no key %s; it takes: %s.", path, name, keys)}
		}

		return argsRefusal{fmt.Sprintf("%s: %s (it takes: %s).", path, strings.TrimPrefix(err.Error(), "json: "), keys)}
	}
	if missing := missingRequired(reflect.ValueOf(into).Elem(), args); len(missing) > 0 {
		return argsRefusal{fmt.Sprintf("%s needs %s.", path, strings.Join(missing, ", "))}
	}

	return nil
}

// missingRequired is the `mcp:"required"` keys args leaves out.
func missingRequired(v reflect.Value, args map[string]any) []string {
	if v.Kind() != reflect.Struct {
		return nil
	}
	var out []string
	for _, f := range structFields(v.Type()) {
		if f.required {
			if value, ok := args[f.name]; !ok || value == nil {
				out = append(out, f.name)
			}
		}
	}

	return out
}

var opSegment = regexp.MustCompile(`^[a-z][A-Za-z0-9]*$`)

// reservedRoots are the first segments a namespace may not take: the
// server's globals and the lower-case ones of JavaScript's, which a root
// would replace in the run sandbox.
var reservedRoots = []string{
	"admin", "describe", "console", "globalThis", "undefined", "eval", "parseInt", "parseFloat",
	"isNaN", "isFinite", "decodeURI", "decodeURIComponent", "encodeURI", "encodeURIComponent",
	"escape", "unescape", "constructor", "toString", "valueOf", "hasOwnProperty",
}

// registry is the server's operations by path, and the levels above them.
type registry struct {
	ops    map[string]Op
	levels map[string]string // namespace path → description
}

func newRegistry(ops []Op, namespaces []Namespace) (*registry, error) {
	reg := &registry{ops: map[string]Op{}, levels: map[string]string{}}
	for _, op := range ops {
		parts := strings.Split(op.Path, ".")
		switch {
		case op.Call == nil:
			return nil, fmt.Errorf("mcp: operation %q has no Call", op.Path)
		case len(parts) < 2 || slices.ContainsFunc(parts, func(p string) bool { return !opSegment.MatchString(p) }):
			return nil, fmt.Errorf("mcp: operation path %q must be dot-separated camelCase segments, a namespace first (blog.posts.list)", op.Path)
		case slices.Contains(reservedRoots, parts[0]):
			return nil, fmt.Errorf("mcp: operation %q is under %q, which the server or JavaScript keeps", op.Path, parts[0])
		}
		if _, dup := reg.ops[op.Path]; dup {
			return nil, fmt.Errorf("mcp: operation %q is declared twice", op.Path)
		}
		reg.ops[op.Path] = op
		for i := 1; i < len(parts); i++ {
			if _, ok := reg.levels[strings.Join(parts[:i], ".")]; !ok {
				reg.levels[strings.Join(parts[:i], ".")] = ""
			}
		}
	}
	for path := range reg.ops {
		if _, clash := reg.levels[path]; clash {
			return nil, fmt.Errorf("mcp: %q is both an operation and a namespace", path)
		}
	}
	for _, ns := range namespaces {
		old, ok := reg.levels[ns.Path]
		switch {
		case !ok:
			return nil, fmt.Errorf("mcp: namespace %q has no operation under it", ns.Path)
		case old != "" && old != ns.Description:
			return nil, fmt.Errorf("mcp: namespace %q is described twice: %q and %q", ns.Path, old, ns.Description)
		}
		reg.levels[ns.Path] = ns.Description
	}

	return reg, nil
}

// visible is the operations a caller may call: a read-only one sees no writes.
func (reg *registry) visible(readOnly bool) []Op {
	out := []Op{}
	for _, op := range reg.ops {
		if readOnly && op.writes {
			continue
		}
		out = append(out, op)
	}
	sort.Slice(out, func(i, j int) bool { return out[i].Path < out[j].Path })

	return out
}

// shown is the levels with an operation the caller may call under them: a
// read-only caller does not learn of a namespace of writes only.
func (reg *registry) shown(readOnly bool) map[string]bool {
	out := map[string]bool{}
	for _, op := range reg.visible(readOnly) {
		parts := strings.Split(op.Path, ".")
		for i := 1; i < len(parts); i++ {
			out[strings.Join(parts[:i], ".")] = true
		}
	}

	return out
}

// roots are the first segments the caller sees, sorted.
func (reg *registry) roots(readOnly bool) []string {
	out := []string{}
	for path := range reg.shown(readOnly) {
		if !strings.Contains(path, ".") {
			out = append(out, path)
		}
	}
	slices.Sort(out)

	return out
}

// call runs the operation at path for r.
func (reg *registry) call(r *web.Request, path string, args map[string]any) (any, error) {
	op, ok := reg.ops[path]
	if !ok || (readOnly(r) && op.writes) { // a reader does not learn a write is there
		return nil, argsRefusal{reg.unknown(path, readOnly(r))}
	}

	return op.Call(r, args)
}

// unknown is the refusal for a path the registry lacks, with the nearest
// names a caller may use.
func (reg *registry) unknown(path string, readOnly bool) string {
	parent := path
	if i := strings.LastIndex(path, "."); i >= 0 {
		parent = path[:i]
	} else {
		parent = ""
	}
	if !reg.shown(readOnly)[parent] && parent != "" {
		return fmt.Sprintf("%s is not in the registry: there is no %s. Levels: %s. describe() lists them.", path, parent, strings.Join(nearest(parent, reg.levelNames(readOnly)), ", "))
	}
	names := []string{}
	for _, child := range reg.children(parent, readOnly) {
		names = append(names, child)
	}

	return fmt.Sprintf("%s is not in the registry. %s has: %s. describe(%q) shows them.", path, or(parent, "The top level"), strings.Join(nearest(path, names), ", "), parent)
}

func (reg *registry) levelNames(readOnly bool) []string {
	out := []string{}
	for path := range reg.shown(readOnly) {
		out = append(out, path)
	}
	slices.Sort(out)

	return out
}

// children are the full paths one level under parent ("" is the top).
func (reg *registry) children(parent string, readOnly bool) []string {
	seen := map[string]bool{}
	add := func(path string) {
		rest := path
		if parent != "" {
			var ok bool
			if rest, ok = strings.CutPrefix(path, parent+"."); !ok {
				return
			}
		}
		head, _, _ := strings.Cut(rest, ".")
		if parent != "" {
			head = parent + "." + head
		}
		seen[head] = true
	}
	for path := range reg.shown(readOnly) {
		add(path)
	}
	for _, op := range reg.visible(readOnly) {
		add(op.Path)
	}
	delete(seen, parent)
	out := make([]string, 0, len(seen))
	for path := range seen {
		out = append(out, path)
	}
	slices.Sort(out)

	return out
}

// nearest orders names by closeness to want, the closest first.
func nearest(want string, names []string) []string {
	out := slices.Clone(names)
	sort.SliceStable(out, func(i, j int) bool { return distance(want, out[i]) < distance(want, out[j]) })

	return out
}

// distance is the Levenshtein distance between a and b.
func distance(a, b string) int {
	prev := make([]int, len(b)+1)
	for j := range prev {
		prev[j] = j
	}
	for i := 1; i <= len(a); i++ {
		cur := make([]int, len(b)+1)
		cur[0] = i
		for j := 1; j <= len(b); j++ {
			cost := 1
			if a[i-1] == b[j-1] {
				cost = 0
			}
			cur[j] = min(prev[j]+1, cur[j-1]+1, prev[j-1]+cost)
		}
		prev = cur
	}

	return prev[len(b)]
}
