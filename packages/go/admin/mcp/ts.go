package mcp

import (
	"encoding/json"
	"fmt"
	"reflect"
	"regexp"
	"slices"
	"strings"
	"time"
)

// TSTyper is a type that prints its own TypeScript in describe, such as a
// union the json tags cannot say.
type TSTyper interface {
	TSType() string
}

// fieldInfo is one JSON key of a struct, embedded structs flattened as
// encoding/json does.
type fieldInfo struct {
	name      string
	typ       reflect.Type
	omitempty bool
	required  bool
	desc      string
	depth     int
}

// structFields is t's JSON keys in order; a key an embedded struct shares
// with a shallower field is the shallower one's, as encoding/json has it.
func structFields(t reflect.Type) []fieldInfo {
	all := embeddedFields(t, 0)
	shallowest := map[string]int{}
	for _, f := range all {
		if d, ok := shallowest[f.name]; !ok || f.depth < d {
			shallowest[f.name] = f.depth
		}
	}
	out := make([]fieldInfo, 0, len(all))
	seen := map[string]bool{}
	for _, f := range all {
		if f.depth == shallowest[f.name] && !seen[f.name] {
			seen[f.name] = true
			out = append(out, f)
		}
	}

	return out
}

func embeddedFields(t reflect.Type, depth int) []fieldInfo {
	for t.Kind() == reflect.Pointer {
		t = t.Elem()
	}
	if t.Kind() != reflect.Struct {
		return nil
	}
	var out []fieldInfo
	for i := range t.NumField() {
		f := t.Field(i)
		tag := f.Tag.Get("json")
		if tag == "-" {
			continue
		}
		name, opts, _ := strings.Cut(tag, ",")
		if f.Anonymous && name == "" {
			if inner := f.Type; inner.Kind() == reflect.Struct || (inner.Kind() == reflect.Pointer && inner.Elem().Kind() == reflect.Struct) {
				out = append(out, embeddedFields(inner, depth+1)...)

				continue
			}
		}
		if !f.IsExported() {
			continue
		}
		out = append(out, fieldInfo{
			name:      or(name, f.Name),
			typ:       f.Type,
			omitempty: strings.Contains(opts, "omitempty") || strings.Contains(opts, "omitzero"),
			required:  f.Tag.Get("mcp") == "required",
			desc:      f.Tag.Get("desc"),
			depth:     depth,
		})
	}

	return out
}

// jsonKeys is the keys a struct decodes.
func jsonKeys(t reflect.Type) []string {
	var out []string
	for _, f := range structFields(t) {
		out = append(out, f.name)
	}

	return out
}

// tsDefs collects the interfaces the printed types name.
type tsDefs struct {
	names map[reflect.Type]string
	taken map[string]reflect.Type
	order []string
	body  map[string]string
}

func newTSDefs() *tsDefs {
	return &tsDefs{names: map[reflect.Type]string{}, taken: map[string]reflect.Type{}, body: map[string]string{}}
}

var (
	timeType    = reflect.TypeFor[time.Time]()
	rawType     = reflect.TypeFor[json.RawMessage]()
	tsTyperType = reflect.TypeFor[TSTyper]()
	marshaler   = reflect.TypeFor[json.Marshaler]()
	// byFieldsType is a type whose MarshalJSON keeps its fields' shape.
	byFieldsType = reflect.TypeFor[interface{ tsByFields() }]()
)

// of is t's TypeScript; input says whether keys are optional unless required
// (arguments) or only when omitempty (answers).
func (d *tsDefs) of(t reflect.Type, input bool) string {
	if t == nil {
		return "any"
	}
	for t.Kind() == reflect.Pointer {
		t = t.Elem()
	}
	if o, ok := reflect.Zero(t).Interface().(interface{ optionalOf() reflect.Type }); ok {
		inner := o.optionalOf()
		ts := d.of(inner, input)
		if nullable(inner) && inner.Kind() != reflect.Interface {
			ts += " | null" // null clears it
		}

		return ts
	}
	if t.Implements(tsTyperType) {
		return reflect.Zero(t).Interface().(TSTyper).TSType()
	}
	if reflect.PointerTo(t).Implements(tsTyperType) {
		return reflect.New(t).Interface().(TSTyper).TSType()
	}
	switch {
	case t == timeType:
		return "string"
	case t == rawType:
		return "any"
	}
	switch t.Kind() {
	case reflect.Pointer:
		return d.of(t.Elem(), input)
	case reflect.Bool:
		return "boolean"
	case reflect.String:
		return "string"
	case reflect.Int, reflect.Int8, reflect.Int16, reflect.Int32, reflect.Int64,
		reflect.Uint, reflect.Uint8, reflect.Uint16, reflect.Uint32, reflect.Uint64,
		reflect.Float32, reflect.Float64:
		if marshals(t) {
			return marshaled(t)
		}

		return "number"
	case reflect.Slice, reflect.Array:
		if t.Elem().Kind() == reflect.Uint8 {
			return "string"
		}
		elem := d.of(t.Elem(), input)
		if strings.ContainsAny(elem, " |") {
			elem = "(" + elem + ")"
		}

		return elem + "[]"
	case reflect.Map:
		return "Record<string, " + d.of(t.Elem(), input) + ">"
	case reflect.Struct:
		return d.structOf(t, input)
	}

	return "any"
}

// structOf is a struct's TypeScript: a JSON column wrapper's V, a marshaler's
// shape, or its fields as an inline object or a named interface.
func (d *tsDefs) structOf(t reflect.Type, input bool) string {
	if f, ok := t.FieldByName("V"); ok && t.NumField() == 1 && f.IsExported() && marshals(t) {
		return d.of(f.Type, input) // a JSON column wrapper (db.JSON[T]) writes its V
	}
	if !t.Implements(byFieldsType) && marshals(t) {
		return marshaled(t)
	}
	if t.Name() == "" {
		return d.object(t, input, "")
	}

	return d.named(t, input)
}

// marshals reports whether t or *t implements json.Marshaler.
func marshals(t reflect.Type) bool {
	return t.Implements(marshaler) || reflect.PointerTo(t).Implements(marshaler)
}

// named is the interface name for t, printing its body once.
func (d *tsDefs) named(t reflect.Type, input bool) string {
	if name, ok := d.names[t]; ok {
		return name
	}
	name := tsName(t.Name())
	if other, ok := d.taken[name]; ok && other != t {
		name = strings.ReplaceAll(t.PkgPath()[strings.LastIndex(t.PkgPath(), "/")+1:], ".", "_") + "_" + name
	}
	d.names[t], d.taken[name] = name, t
	d.order = append(d.order, name)
	d.body[name] = "" // a recursive type names itself
	d.body[name] = "interface " + name + " " + d.object(t, input, "")

	return name
}

// object is `{ key?: type; … }`, each key under its desc comment.
func (d *tsDefs) object(t reflect.Type, input bool, indent string) string {
	fields := structFields(t)
	if len(fields) == 0 {
		return "{}"
	}
	lines := []string{}
	for _, f := range fields {
		optional, typ := "?", d.of(f.typ, input)
		if f.required || (!input && !f.omitempty) {
			optional = ""
		}
		if !input && !f.omitempty && f.typ.Kind() == reflect.Pointer && typ != "any" {
			typ += " | null" // an answer writes a nil pointer as null
		}
		typ = strings.ReplaceAll(typ, "\n", "\n"+indent+"  ") // a nested object, printed at the top
		if f.desc != "" {
			lines = append(lines, indent+"  /** "+f.desc+" */")
		}
		lines = append(lines, fmt.Sprintf("%s  %s%s: %s;", indent, f.name, optional, typ))
	}

	return "{\n" + strings.Join(lines, "\n") + "\n" + indent + "}"
}

// marshaled is the TypeScript of a type that writes its own JSON, read off
// what its zero value writes: a decimal written as text is a string. A zero
// value that writes null, an object or an array says nothing: any.
func marshaled(t reflect.Type) string {
	raw, err := json.Marshal(reflect.New(t).Interface())
	if err != nil || len(raw) == 0 {
		return "any"
	}
	switch raw[0] {
	case '"':
		return "string"
	case 't', 'f':
		return "boolean"
	case '-', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9':
		return "number"
	}

	return "any"
}

// definitions is the interfaces the printed types named, in order.
func (d *tsDefs) definitions() string {
	out := make([]string, 0, len(d.order))
	for _, name := range d.order {
		out = append(out, d.body[name])
	}

	return strings.Join(out, "\n")
}

// hasRequired says whether an argument type has a required key.
func hasRequired(t reflect.Type) bool {
	return t != nil && slices.ContainsFunc(structFields(t), func(f fieldInfo) bool { return f.required })
}

var genericArgs = regexp.MustCompile(`\[(.*)\]$`)

// tsName is a Go type name TypeScript can declare: Page[pkg.Product] is PageOfProduct.
func tsName(name string) string {
	m := genericArgs.FindStringSubmatchIndex(name)
	if m == nil {
		return name
	}
	parts := []string{}
	for _, arg := range strings.Split(name[m[2]:m[3]], ",") {
		arg = strings.TrimSpace(arg)
		arg = arg[strings.LastIndexAny(arg, "./")+1:]
		if arg == "interface {}" || arg == "{}" || arg == "any" {
			arg = "Any"
		}
		parts = append(parts, strings.ToUpper(arg[:1])+arg[1:])
	}

	return name[:m[0]] + "Of" + strings.Join(parts, "And")
}

// schemaTS is a JSON schema as TypeScript, nested objects with their
// properties (sorted) and descriptions as comments.
func schemaTS(schema map[string]any, indent string) string {
	if schema == nil {
		return "any"
	}
	if values := enumValues(schema["enum"]); values != nil {
		return tsType(schema)
	}
	if kinds := requiredKeys(schema["type"]); len(kinds) > 0 { // []string, or []any from JSON
		parts := []string{}
		for _, kind := range kinds {
			parts = append(parts, schemaTS(map[string]any{"type": kind, "items": schema["items"], "properties": schema["properties"]}, indent))
		}

		return strings.Join(parts, " | ")
	}
	switch schema["type"] {
	case "null":
		return "null"
	case "array":
		elem := schemaTS(bag(schema["items"]), indent)
		if strings.ContainsAny(elem, " |") && !strings.HasPrefix(elem, "{") {
			elem = "(" + elem + ")"
		}

		return elem + "[]"
	case "object":
		properties := bag(schema["properties"])
		if len(properties) == 0 {
			return "Record<string, any>"
		}
		required := schemaRequired(schema)
		lines := []string{}
		for _, key := range propertyOrder(schema) {
			property := bag(properties[key])
			if text, _ := property["description"].(string); text != "" {
				lines = append(lines, indent+"  /** "+strings.ReplaceAll(text, "*/", "* /")+" */")
			}
			optional := "?"
			if slices.Contains(required, key) {
				optional = ""
			}
			lines = append(lines, fmt.Sprintf("%s  %s%s: %s;", indent, key, optional, schemaTS(property, indent+"  ")))
		}

		return "{\n" + strings.Join(lines, "\n") + "\n" + indent + "}"
	}
	if schema["type"] == nil && schema["properties"] == nil {
		return "any"
	}

	return tsType(schema)
}

func schemaRequired(schema map[string]any) []string {
	var out []string
	switch list := schema["required"].(type) {
	case []string:
		out = list
	case []any:
		for _, v := range list {
			if s, ok := v.(string); ok {
				out = append(out, s)
			}
		}
	}

	return out
}
