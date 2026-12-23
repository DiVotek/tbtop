package mcp

import (
	"encoding/json"
	"reflect"
	"strconv"

	"go.laravel.com/web"
)

// Registry is a set of operations for the host's own Go code to call: the
// same ones, behind the same middleware, that Config.Ops gives the run tool
// and NewAPI serves over HTTP. A panel page calls them so that a rule lives in
// the operation alone. It signs nobody in and runs no panel's Gates: call it
// from a request that already passed them.
type Registry struct{ reg *registry }

// NewRegistry is the operations declare declares, each call wrapped in middleware.
func NewRegistry(declare func(o *Ops), middleware ...Middleware) (*Registry, error) {
	reg, err := buildRegistry(declare, middleware)
	if err != nil {
		return nil, err
	}

	return &Registry{reg: reg}, nil
}

// Paths are the operations r's caller may call, sorted.
func (g *Registry) Paths(r *web.Request) []string {
	out := []string{}
	for _, op := range g.reg.visible(readOnly(r)) {
		out = append(out, op.Path)
	}

	return out
}

// Writes reports an operation that changes data.
func (g *Registry) Writes(path string) bool { return g.reg.ops[path].writes }

// Call runs the operation at path as the user in r's context. A number may
// come as text, as a form's select and a table's selection send their keys.
// The refusal of a path that is not there names the nearest ones.
func (g *Registry) Call(r *web.Request, path string, args map[string]any) (any, error) {
	if op, ok := g.reg.ops[path]; ok && op.in != nil {
		args, _ = numbers(args, op.in).(map[string]any)
	}

	return g.reg.call(r, path, args)
}

// Describe is what a script's describe prints: no path the namespaces, one
// path that level, several operations together.
func (g *Registry) Describe(r *web.Request, paths ...string) (string, error) {
	switch len(paths) {
	case 0:
		return g.reg.describe("", readOnly(r))
	case 1:
		return g.reg.describe(paths[0], readOnly(r))
	}

	return g.reg.describeOps(paths, readOnly(r))
}

// numbers is value with numeric text as a number wherever t holds one.
func numbers(value any, t reflect.Type) any {
	for t.Kind() == reflect.Pointer {
		t = t.Elem()
	}
	if o, ok := reflect.Zero(t).Interface().(interface{ optionalOf() reflect.Type }); ok {
		return numbers(value, o.optionalOf())
	}
	switch v := value.(type) {
	case string:
		switch t.Kind() {
		case reflect.Int, reflect.Int8, reflect.Int16, reflect.Int32, reflect.Int64,
			reflect.Uint, reflect.Uint8, reflect.Uint16, reflect.Uint32, reflect.Uint64, reflect.Float32, reflect.Float64:
			if _, err := strconv.ParseFloat(v, 64); err == nil && json.Valid([]byte(v)) {
				return json.Number(v)
			}
		}
	case []any:
		if t.Kind() != reflect.Slice {
			return v
		}
		out := make([]any, len(v))
		for i, item := range v {
			out[i] = numbers(item, t.Elem())
		}

		return out
	case map[string]any:
		if t.Kind() != reflect.Struct {
			return v
		}
		out := make(map[string]any, len(v))
		types := map[string]reflect.Type{}
		for _, f := range structFields(t) {
			types[f.name] = f.typ
		}
		for key, item := range v {
			out[key] = item
			if ft := types[key]; ft != nil {
				out[key] = numbers(item, ft)
			}
		}

		return out
	}

	return value
}

// Optional is an argument that knows whether it was sent, for an update that
// writes only what the caller names: left out keeps the stored value, null is
// T's zero value (nil for a pointer T). Tag it `json:"name,omitzero"`.
type Optional[T any] struct {
	Sent  bool
	Value T
}

// UnmarshalJSON marks o as sent.
func (o *Optional[T]) UnmarshalJSON(raw []byte) error {
	o.Sent = true

	return json.Unmarshal(raw, &o.Value)
}

// MarshalJSON writes the value alone.
func (o Optional[T]) MarshalJSON() ([]byte, error) { return json.Marshal(o.Value) }

// Into writes a sent value to target.
func (o Optional[T]) Into(target *T) {
	if o.Sent {
		*target = o.Value
	}
}

func (Optional[T]) optionalOf() reflect.Type { return reflect.TypeFor[T]() }
