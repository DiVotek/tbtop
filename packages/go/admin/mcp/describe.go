package mcp

import (
	"fmt"
	"reflect"
	"strings"
)

// describe is one level of the registry as TypeScript text: "" the roots, a
// namespace its namespaces and operations with their types, an operation
// itself. A read-only caller sees no write operation.
func (reg *registry) describe(path string, readOnly bool) (string, error) {
	path = strings.Trim(strings.TrimSpace(path), ".")
	if op, ok := reg.ops[path]; ok && !(readOnly && op.Writes) {
		return reg.render(path, []Op{op}, nil), nil
	}
	if _, ok := reg.levels[path]; !ok && path != "" {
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

	return reg.render(path, ops, levels), nil
}

func (reg *registry) render(path string, ops []Op, levels []string) string {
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
	defs := newTSDefs()
	where := false
	namespace := path
	if _, isOp := reg.ops[path]; isOp {
		namespace = path[:strings.LastIndex(path, ".")]
	}
	body := []string{}
	for _, op := range ops {
		body = append(body, opDeclaration(op, defs))
		where = where || len(op.Fields) > 0 || (op.in != nil && takesWhere(op.in))
	}
	lines = append(lines, "declare namespace "+namespace+" {", strings.Join(body, "\n"), "}")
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
	if op.Writes {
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
