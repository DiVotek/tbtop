package admin

import (
	"encoding/json"
	"strings"
)

// Deps are the dependsOn parents' values a closure sees: declared keys only,
// scalars as strings, booleans "1"/"0", empty values dropped. A multi-value
// parent (multiple select, tags, checkbox list) is a JSON array of strings and
// a daterange a JSON object; List and Range read them.
//
// A closure takes either Deps or map[string]string: the same map, so an older
// closure reads a list with admin.Deps(deps).List("tags").
type Deps map[string]string

// String is the parent's value as sent: a scalar, or the JSON of a list or range.
func (d Deps) String(field string) string { return d[field] }

// Has reports a non-empty value for the parent.
func (d Deps) Has(field string) bool { return d[field] != "" }

// List is a multi-value parent's values; a scalar parent is a one-item list.
func (d Deps) List(field string) []string {
	raw, ok := d[field]
	if !ok || raw == "" {
		return nil
	}
	var list []string
	if strings.HasPrefix(raw, "[") && json.Unmarshal([]byte(raw), &list) == nil {
		return list
	}

	return []string{raw}
}

// Range is a daterange parent's ends; an open end is "".
func (d Deps) Range(field string) (from, to string) {
	var ends map[string]string
	if raw := d[field]; strings.HasPrefix(raw, "{") && json.Unmarshal([]byte(raw), &ends) == nil {
		return ends["from"], ends["to"]
	}

	return "", ""
}

// depText is one parent's value in Deps, ok false when it is dropped: a list
// or a map of scalars is JSON, a nested value or an empty one is dropped.
func depText(value any) (string, bool) {
	if text, ok := scalarText(value); ok {
		return text, text != ""
	}
	switch v := value.(type) {
	case []any:
		return encodedDep(depList(v))
	case []string:
		return encodedDep(depList(anySlice(v)))
	case map[string]any:
		return encodedDep(depMap(v))
	}

	return "", false
}

// depWire is one parent's value as the client holds it, for initialDeps.
func depWire(value any) (any, bool) {
	if text, ok := scalarText(value); ok {
		return text, text != ""
	}
	switch v := value.(type) {
	case []any:
		list := depList(v)
		return list, len(list) > 0
	case []string:
		list := depList(anySlice(v))
		return list, len(list) > 0
	case map[string]any:
		m := depMap(v)
		return m, len(m) > 0
	}

	return nil, false
}

func depList(items []any) []string {
	out := []string{}
	for _, item := range items {
		if text, ok := scalarText(item); ok && text != "" {
			out = append(out, text)
		}
	}

	return out
}

func depMap(items map[string]any) map[string]string {
	out := map[string]string{}
	for key, item := range items {
		if text, ok := scalarText(item); ok && text != "" {
			out[key] = text
		}
	}

	return out
}

func encodedDep[V []string | map[string]string](value V) (string, bool) {
	if len(value) == 0 {
		return "", false
	}
	encoded, err := json.Marshal(value)

	return string(encoded), err == nil
}

func anySlice(items []string) []any {
	out := make([]any, len(items))
	for i, item := range items {
		out[i] = item
	}

	return out
}

// DependencyWire is the parents' values as the client holds them: declared
// keys only, lists and ranges as values, empty ones dropped.
func DependencyWire[V any](declared []string, bag map[string]V) map[string]any {
	out := map[string]any{}
	for _, field := range declared {
		if value, ok := depWire(resolveDep(bag, field)); ok {
			out[field] = value
		}
	}

	return out
}

// RangesCallback is a DisabledRanges closure, with Deps or the plain map.
type RangesCallback interface {
	RangesFunc | func(*Ctx, map[string]string) ([]DayRange, error) | func(*Ctx, Deps) ([]DayRange, error)
}

// RelationQueryCallback is a relation Query closure, with Deps or the plain map.
type RelationQueryCallback interface {
	RelationQuery | func(*Ctx, map[string]string) (any, error) | func(*Ctx, Deps) (any, error)
}

// RelationCreateCallback is a relation Creatable closure, with Deps or the plain map.
type RelationCreateCallback interface {
	RelationCreate |
		func(*Ctx, map[string]any, map[string]string) (map[string]any, error) |
		func(*Ctx, map[string]any, Deps) (map[string]any, error)
}

// CreateOptionCallback is a select Creatable closure: without the parents, or
// with them as Deps or the plain map.
type CreateOptionCallback interface {
	CreateOption |
		func(*Ctx, map[string]any) (Choice, error) |
		func(*Ctx, map[string]any, map[string]string) (Choice, error) |
		func(*Ctx, map[string]any, Deps) (Choice, error)
}

// RegionRenderCallback is a live region's Render closure, with Deps or the plain map.
type RegionRenderCallback interface {
	RegionRender | func(*Ctx, map[string]string, *S) ([]Node, error) | func(*Ctx, Deps, *S) ([]Node, error)
}

func rangesFunc[F RangesCallback](fn F) RangesFunc {
	switch v := any(fn).(type) {
	case RangesFunc:
		return v
	case func(*Ctx, map[string]string) ([]DayRange, error):
		return v
	case func(*Ctx, Deps) ([]DayRange, error):
		return func(ctx *Ctx, deps map[string]string) ([]DayRange, error) { return v(ctx, deps) }
	}

	return nil
}

func relationQuery[F RelationQueryCallback](fn F) RelationQuery {
	switch v := any(fn).(type) {
	case RelationQuery:
		return v
	case func(*Ctx, map[string]string) (any, error):
		return v
	case func(*Ctx, Deps) (any, error):
		return func(ctx *Ctx, deps map[string]string) (any, error) { return v(ctx, deps) }
	}

	return nil
}

func relationCreateFunc[F RelationCreateCallback](fn F) RelationCreate {
	switch v := any(fn).(type) {
	case RelationCreate:
		return v
	case func(*Ctx, map[string]any, map[string]string) (map[string]any, error):
		return v
	case func(*Ctx, map[string]any, Deps) (map[string]any, error):
		return func(ctx *Ctx, validated map[string]any, deps map[string]string) (map[string]any, error) {
			return v(ctx, validated, deps)
		}
	}

	return nil
}

// createWithDeps is how a select's creatable closure runs: with its parents.
type createWithDeps func(ctx *Ctx, validated map[string]any, deps Deps) (Choice, error)

func selectCreateFunc[F CreateOptionCallback](fn F) createWithDeps {
	switch v := any(fn).(type) {
	case CreateOption:
		return func(ctx *Ctx, validated map[string]any, _ Deps) (Choice, error) { return v(ctx, validated) }
	case func(*Ctx, map[string]any) (Choice, error):
		return func(ctx *Ctx, validated map[string]any, _ Deps) (Choice, error) { return v(ctx, validated) }
	case func(*Ctx, map[string]any, map[string]string) (Choice, error):
		return func(ctx *Ctx, validated map[string]any, deps Deps) (Choice, error) { return v(ctx, validated, deps) }
	case func(*Ctx, map[string]any, Deps) (Choice, error):
		return v
	}

	return nil
}

func regionRender[F RegionRenderCallback](fn F) RegionRender {
	switch v := any(fn).(type) {
	case RegionRender:
		return v
	case func(*Ctx, map[string]string, *S) ([]Node, error):
		return v
	case func(*Ctx, Deps, *S) ([]Node, error):
		return func(ctx *Ctx, deps map[string]string, s *S) ([]Node, error) { return v(ctx, deps, s) }
	}

	return nil
}
