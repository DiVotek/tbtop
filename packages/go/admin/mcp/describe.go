package mcp

import (
	"fmt"
	"reflect"
	"slices"
	"sort"
	"strings"
)

// describe is one level of the registry as TypeScript text: "" the roots, a
// namespace its namespaces and a line per operation (its arguments' and
// answer's type names and what it does), an operation its whole declaration
// with the types it names. Several operation paths, comma-separated (the
// sandbox joins describe's array so), print together, their types once. A
// read-only caller sees no write operation.
func (reg *registry) describe(path string, readOnly bool) (string, error) {
	path = strings.Trim(strings.TrimSpace(path), ".")
	if strings.Contains(path, ",") {
		return reg.describeOps(strings.Split(path, ","), readOnly)
	}
	if op, ok := reg.ops[path]; ok && !(readOnly && op.writes) {
		return reg.render(path, []Op{op}), nil
	}
	if !reg.shown(readOnly)[path] && path != "" {
		return "", argsRefusal{reg.unknown(path, readOnly)}
	}
	var ops []Op
	var levels []string
	for _, child := range reg.children(path, readOnly) {
		if op, ok := reg.ops[child]; ok {
			ops = append(ops, op)
		} else {
			levels = append(levels, child)
		}
	}

	return reg.index(path, ops, levels), nil
}

// describeOps declares the operations at paths, the types they name once.
func (reg *registry) describeOps(paths []string, readOnly bool) (string, error) {
	if len(paths) == 0 {
		return "", argsRefusal{"A list names at least one operation: describe([\"blog.posts.get\"])."}
	}
	var ops []Op
	for _, path := range paths {
		path = strings.Trim(strings.TrimSpace(path), ".")
		if path == "" {
			return "", argsRefusal{"A list names operations, none of them empty: describe([\"blog.posts.get\"])."}
		}
		op, ok := reg.ops[path]
		if !ok || (readOnly && op.writes) {
			if reg.shown(readOnly)[path] {
				return "", argsRefusal{fmt.Sprintf("%s is a namespace: describe it alone; a list names operations.", path)}
			}

			return "", argsRefusal{reg.unknown(path, readOnly)}
		}
		ops = append(ops, op)
	}

	return reg.render("", ops), nil
}

// index is a namespace's level: its sub-namespaces and a line per operation.
func (reg *registry) index(path string, ops []Op, levels []string) string {
	lines := []string{}
	if path == "" {
		lines = append(lines, "// The registry's namespaces; describe(\"<name>\") prints one.")
	} else if text := reg.levels[path]; text != "" {
		lines = append(lines, "// "+path+": "+text)
	}
	for _, level := range levels {
		line := "// describe(\"" + level + "\")"
		if text := reg.levels[level]; text != "" {
			line += ": " + summary(text)
		}
		lines = append(lines, line)
	}
	if len(ops) == 0 {
		return strings.Join(lines, "\n") + "\n"
	}
	first := ops[0].Path
	lines = append(lines, "// An operation's arguments and answer: describe(\""+first+"\"); several at once: describe([\""+first+"\", …]).",
		"declare namespace "+path+" {")
	for _, op := range ops {
		lines = append(lines, opLine(op))
	}
	lines = append(lines, "}")

	return strings.Join(lines, "\n") + "\n"
}

// opLine is op in one line: its signature with type names only, and the
// first sentence of what it does.
func opLine(op Op) string {
	name := op.Path[strings.LastIndex(op.Path, ".")+1:]
	defs := newTSDefs()
	args := "args?: {}"
	switch {
	case op.in != nil:
		optional := "?"
		if hasRequired(op.in) {
			optional = ""
		}
		args = "args" + optional + ": " + oneLine(defs.of(op.in, true))
	case op.Input != nil:
		required := schemaRequired(op.Input)
		optional := "?"
		if len(required) > 0 {
			optional = ""
		}
		args = "args" + optional + ": " + schemaKeys(op.Input, required)
	}
	out := "any"
	if op.out != nil {
		out = oneLine(defs.of(op.out, false))
	}
	kind := "Reads."
	if op.writes {
		kind = "Changes data."
	}

	return fmt.Sprintf("  function %s(%s): %s; // %s %s", name, args, out, summary(op.Description), kind)
}

// oneLine is a type in one line: an inline object type becomes {…}, what
// wraps it ([], Record<…>, | null) stays. A union of inline objects shows
// as one {…}; the operation's own describe prints each.
func oneLine(ts string) string {
	open, end := strings.Index(ts, "{"), strings.LastIndex(ts, "}")
	if !strings.Contains(ts, "\n") || open < 0 || end < open {
		return ts
	}

	return ts[:open] + "{…}" + ts[end+1:]
}

// schemaKeys are a JSON schema's properties as {a, b?}: the names only.
func schemaKeys(schema map[string]any, required []string) string {
	props, _ := schema["properties"].(map[string]any)
	keys := make([]string, 0, len(props))
	for key := range props {
		keys = append(keys, key)
	}
	sort.Strings(keys)
	for i, key := range keys {
		if !slices.Contains(required, key) {
			keys[i] = key + "?"
		}
	}

	return "{" + strings.Join(keys, ", ") + "}"
}

// render declares ops whole, by namespace, the types they name once.
func (reg *registry) render(path string, ops []Op) string {
	lines := []string{}
	if text := reg.levels[path]; path != "" && text != "" {
		lines = append(lines, "// "+path+": "+text)
	}
	defs := newTSDefs()
	where := false
	var namespaces []string
	byNamespace := map[string][]string{}
	for _, op := range ops {
		namespace := op.Path[:max(strings.LastIndex(op.Path, "."), 0)]
		if _, seen := byNamespace[namespace]; !seen {
			namespaces = append(namespaces, namespace)
		}
		byNamespace[namespace] = append(byNamespace[namespace], opDeclaration(op, defs))
		where = where || len(op.Fields) > 0 || (op.in != nil && takesWhere(op.in))
	}
	for _, namespace := range namespaces {
		lines = append(lines, "declare namespace "+namespace+" {", strings.Join(byNamespace[namespace], "\n"), "}")
	}
	if d := defs.definitions(); d != "" {
		lines = append(lines, d)
	}
	if where {
		lines = append(lines, whereTS)
	}

	return strings.Join(lines, "\n") + "\n"
}

func opDeclaration(op Op, defs *tsDefs) string {
	name := op.Path[strings.LastIndex(op.Path, ".")+1:]
	args := "args?: Record<string, any>"
	if op.in == nil && op.Input != nil {
		optional := "?"
		if len(schemaRequired(op.Input)) > 0 {
			optional = ""
		}
		args = "args" + optional + ": " + schemaTS(op.Input, "  ")
	}
	if op.in != nil {
		optional := "?"
		if hasRequired(op.in) {
			optional = ""
		}
		args = "args" + optional + ": " + defs.of(op.in, true)
	}
	out := "any"
	if op.out != nil {
		out = defs.of(op.out, false)
	}
	kind := "Reads."
	if op.writes {
		kind = "Changes data."
	}
	doc := strings.ReplaceAll(strings.TrimSpace(op.Description), "*/", "* /")
	doc = strings.ReplaceAll(doc, "\n", "\n   * ")

	return fmt.Sprintf("  /**\n   * %s %s%s\n   */\n  function %s(%s): %s;", doc, kind, describeFields(op.Fields), name, args, out)
}

var whereType = reflect.TypeFor[Where]()

func takesWhere(t reflect.Type) bool {
	for _, f := range structFields(t) {
		ft := f.typ
		for ft.Kind() == reflect.Pointer || ft.Kind() == reflect.Slice {
			ft = ft.Elem()
		}
		if ft == whereType {
			return true
		}
	}

	return false
}
