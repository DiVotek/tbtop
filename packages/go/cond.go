package admin

import "fmt"

// Cond is a serializable condition: the client evaluates it against form data
// for hiddenIf/disabledIf/requiredIf. Its JSON is the locked wire shape.
type Cond struct {
	data map[string]any
}

// Wire implements Wirer.
func (c Cond) Wire(*Ctx) (any, error) { return c.data, nil }

func CondEq(field string, value any) Cond  { return Cond{map[string]any{"op": "eq", "field": field, "value": value}} }
func CondNeq(field string, value any) Cond { return Cond{map[string]any{"op": "neq", "field": field, "value": value}} }
func CondIn(field string, values ...any) Cond {
	return Cond{map[string]any{"op": "in", "field": field, "value": nonNilList(values)}}
}
func CondNotIn(field string, values ...any) Cond {
	return Cond{map[string]any{"op": "notIn", "field": field, "value": nonNilList(values)}}
}
func CondEmpty(field string) Cond    { return Cond{map[string]any{"op": "empty", "field": field}} }
func CondNotEmpty(field string) Cond { return Cond{map[string]any{"op": "notEmpty", "field": field}} }
func CondTruthy(field string) Cond   { return Cond{map[string]any{"op": "truthy", "field": field}} }
func CondGt(field string, value any) Cond  { return Cond{map[string]any{"op": "gt", "field": field, "value": value}} }
func CondGte(field string, value any) Cond { return Cond{map[string]any{"op": "gte", "field": field, "value": value}} }
func CondLt(field string, value any) Cond  { return Cond{map[string]any{"op": "lt", "field": field, "value": value}} }
func CondLte(field string, value any) Cond { return Cond{map[string]any{"op": "lte", "field": field, "value": value}} }
func CondAll(conds ...Cond) Cond     { return Cond{map[string]any{"op": "all", "conds": conds}} }
func CondAny(conds ...Cond) Cond     { return Cond{map[string]any{"op": "any", "conds": conds}} }
func CondNot(cond Cond) Cond         { return Cond{map[string]any{"op": "not", "cond": cond}} }
func CondServer() Cond               { return Cond{map[string]any{"op": "server"}} }

// If builds a Cond from the shorthand every *If() method accepts:
// =, !=, >, >=, <, <=, in, not in, empty, not empty, truthy.
func If(field, op string, value ...any) Cond {
	var v any
	if len(value) > 0 {
		v = value[0]
	}
	switch op {
	case "=":
		return CondEq(field, v)
	case "!=":
		return CondNeq(field, v)
	case ">":
		return CondGt(field, v)
	case ">=":
		return CondGte(field, v)
	case "<":
		return CondLt(field, v)
	case "<=":
		return CondLte(field, v)
	case "in":
		return CondIn(field, listOf(value)...)
	case "not in":
		return CondNotIn(field, listOf(value)...)
	case "empty":
		return CondEmpty(field)
	case "not empty":
		return CondNotEmpty(field)
	case "truthy":
		return CondTruthy(field)
	}
	panic(fmt.Sprintf("admin: unknown condition operator %q", op))
}

func (c Cond) op() string { s, _ := c.data["op"].(string); return s }

func (c Cond) field() string { s, _ := c.data["field"].(string); return s }

func listOf(values []any) []any {
	if len(values) == 1 {
		if list := asList(values[0]); list != nil {
			return list
		}
	}

	return values
}

func nonNilList(values []any) []any {
	if values == nil {
		return []any{}
	}

	return values
}
