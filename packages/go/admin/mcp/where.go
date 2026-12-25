package mcp

import (
	"bytes"
	"encoding/json"
	"fmt"
	"slices"
	"strings"

	"go.laravel.com/db"
)

// Where is the filter a list operation takes: a condition
// ({field, op, value}) or a group of them (all, any, not). The fields are
// the ones the operation declares; Fields.Apply turns the tree into SQL with
// bound values.
//
//	{ all: [
//	  { field: "price", op: "between", value: [500, 1200] },
//	  { any: [{ field: "title", op: "contains", value: "wool" }, { field: "tags.name", op: "in", value: ["wool"] }] },
//	] }
type Where struct {
	All   []Where `json:"all,omitempty"`
	Any   []Where `json:"any,omitempty"`
	Not   *Where  `json:"not,omitempty"`
	Field string  `json:"field,omitempty"`
	Op    string  `json:"op,omitempty"`
	Value any     `json:"value,omitempty"`
}

// TSType prints Where for describe.
func (Where) TSType() string { return "Where" }

// whereTS is the Where type describe prints beside an operation that takes one.
const whereTS = `type Where =
  | { all: Where[] } | { any: Where[] } | { not: Where }
  | { field: string; op: "eq" | "ne" | "lt" | "lte" | "gt" | "gte" | "contains" | "starts_with"; value: string | number | boolean }
  | { field: string; op: "between"; value: [any, any] }
  | { field: string; op: "in"; value: any[] }
  | { field: string; op: "null"; value: boolean };`

// Operators a condition may use.
var whereOps = []string{"eq", "ne", "lt", "lte", "gt", "gte", "between", "in", "contains", "starts_with", "null"}

// List is the arguments every list operation shares; embed it in the
// operation's input type.
type List struct {
	Where  *Where   `json:"where,omitempty" desc:"Filter over the fields describe lists for this operation."`
	Sort   []string `json:"sort,omitempty" desc:"Fields to order by, \"-\" first for descending: [\"-updated_at\", \"id\"]."`
	Fields []string `json:"fields,omitempty" desc:"Keys to keep in each item (\"variants.sku\" keeps sku in each variant); all when empty."`
	Limit  int      `json:"limit,omitempty" desc:"Items per answer: default 50, at most 500."`
	Offset int      `json:"offset,omitempty" desc:"Items to skip."`
}

// Page is a list operation's answer: the items, and whether more follow.
// Build it with PageOf, which keeps only the keys the agent asked for.
type Page[T any] struct {
	Items []T  `json:"items"`
	More  bool `json:"more" desc:"More items follow: ask again with offset + limit."`
	// Total is how many match in all, when the operation counts (it embeds
	// Counted) and the caller asked: see WithTotal.
	Total *int `json:"total,omitempty" desc:"Matches in all, when asked with total: true."`
	keep  []string
}

// WithTotal is p with the number of matches on all pages.
func (p Page[T]) WithTotal(n int) Page[T] {
	p.Total = &n

	return p
}

func (Page[T]) tsByFields() {}

// MarshalJSON writes the items with only the kept keys.
func (p Page[T]) MarshalJSON() ([]byte, error) {
	items := make([]any, len(p.Items))
	for i, item := range p.Items {
		kept, err := Project(item, p.keep)
		if err != nil {
			return nil, err
		}
		items[i] = kept
	}
	if p.Items == nil {
		items = []any{}
	}

	return json.Marshal(struct {
		Items []any `json:"items"`
		More  bool  `json:"more"`
		Total *int  `json:"total,omitempty"`
	}{items, p.More, p.Total})
}

// Field is one field a list operation's Where and Sort may name.
type Field struct {
	// Name is how the agent writes it: "price", or "variants.price" for a
	// field of related rows.
	Name string
	// Type is what describe prints: string, number, boolean, date or id.
	Type string
	// Column is the SQL column, qualified when the query joins
	// ("posts.title"); default Name.
	Column string
	// Related makes the field one of related rows: a condition on it holds
	// when some related row matches (EXISTS). Related fields do not sort.
	Related *Related
	// Desc says what the field holds, when its name does not.
	Desc string
}

// Related is the rows a related field lives on: Table's rows whose Key
// equals the outer query's Outer column (a pivot table works the same way).
type Related struct {
	Table, Key, Outer string
	// Scope narrows the related rows (soft-deleted ones out); nil is all.
	Scope func(q *db.Query) *db.Query
}

// Fields is a list operation's filterable and sortable fields.
type Fields []Field

func (fs Fields) find(name string) (Field, error) {
	i := slices.IndexFunc(fs, func(f Field) bool { return f.Name == name })
	if i < 0 {
		names := make([]string, len(fs))
		for j, f := range fs {
			names[j] = f.Name
		}

		return Field{}, argsRefusal{fmt.Sprintf("where: no field %q; the fields are: %s.", name, strings.Join(nearest(name, names), ", "))}
	}

	return fs[i], nil
}

// Filter is q narrowed by where, without an order or a page: for a count or a
// sum over what a list with the same where answers. nil is all of q.
func (fs Fields) Filter(q *db.Query, where *Where) (*db.Query, error) {
	if where == nil {
		return q, nil
	}

	return fs.where(q, *where, false, 0)
}

// Apply is q filtered by list.Where, ordered by list.Sort (then by
// tiebreak, so pages hold still) and cut to one page with a row to spare: a
// query that returns more than Limit rows has more.
func (fs Fields) Apply(q *db.Query, list List, tiebreak string) (*db.Query, error) {
	if list.Where != nil {
		var err error
		if q, err = fs.where(q, *list.Where, false, 0); err != nil {
			return nil, err
		}
	}
	for _, key := range list.Sort {
		name, desc := strings.CutPrefix(key, "-")
		f, err := fs.find(name)
		if err != nil {
			return nil, err
		}
		if f.Related != nil {
			return nil, argsRefusal{fmt.Sprintf("sort: %s is a field of related rows and does not sort.", name)}
		}
		if desc {
			q = q.OrderByDesc(or(f.Column, f.Name))
		} else {
			q = q.OrderBy(or(f.Column, f.Name))
		}
	}
	if tiebreak != "" {
		q = q.OrderBy(tiebreak)
	}

	return q.Limit(list.limit() + 1).Offset(max(list.Offset, 0)), nil
}

func (l List) limit() int {
	switch {
	case l.Limit <= 0:
		return 50
	case l.Limit > 500:
		return 500
	}

	return l.Limit
}

// PageOf is the answer for rows read with a query Fields.Apply cut: the
// spare row, if any, only says more follow. Each item keeps list.Fields.
func PageOf[T any](rows []T, list List) Page[T] {
	more := len(rows) > list.limit()
	if more {
		rows = rows[:list.limit()]
	}

	return Page[T]{Items: rows, More: more, keep: list.Fields}
}

const maxWhereDepth = 16

// where adds node to q; negate pushes a not down to the conditions.
func (fs Fields) where(q *db.Query, node Where, negate bool, depth int) (*db.Query, error) {
	if depth > maxWhereDepth {
		return nil, argsRefusal{"where: nested deeper than 16 levels."}
	}
	groups := 0
	for _, set := range []bool{len(node.All) > 0, len(node.Any) > 0, node.Not != nil, node.Field != ""} {
		if set {
			groups++
		}
	}
	if groups != 1 {
		return nil, argsRefusal{`where: each node is one of {all: [...]}, {any: [...]}, {not: {...}} or {field, op, value}.`}
	}
	switch {
	case node.Not != nil:
		return fs.where(q, *node.Not, !negate, depth+1)
	case node.Field != "":
		return fs.condition(q, node, negate)
	}
	children, or := node.All, false
	if len(node.Any) > 0 {
		children, or = node.Any, true
	}
	if negate { // not(all) is any(not), not(any) is all(not)
		or = !or
	}
	var failed error
	group := func(inner *db.Query) *db.Query {
		for _, child := range children {
			add := inner.WhereGroup
			if or {
				add = inner.OrWhereGroup
			}
			inner = add(func(leaf *db.Query) *db.Query {
				out, err := fs.where(leaf, child, negate, depth+1)
				if err != nil {
					failed = err

					return leaf
				}

				return out
			})
		}

		return inner
	}
	q = q.WhereGroup(group)

	return q, failed
}

// condition adds one {field, op, value}.
func (fs Fields) condition(q *db.Query, node Where, negate bool) (*db.Query, error) {
	f, err := fs.find(node.Field)
	if err != nil {
		return nil, err
	}
	if !slices.Contains(whereOps, node.Op) {
		return nil, argsRefusal{fmt.Sprintf("where: %s has no operator %q; the operators are: %s.", node.Field, node.Op, strings.Join(whereOps, ", "))}
	}
	if f.Related != nil {
		rel := f.Related
		sub := db.Table(rel.Table).SelectRaw("1").WhereColumn(rel.Table+"."+rel.Key, "=", rel.Outer)
		if rel.Scope != nil {
			sub = rel.Scope(sub)
		}
		column := or(f.Column, lastSegment(f.Name))
		if !strings.Contains(column, ".") {
			column = rel.Table + "." + column
		}
		if sub, err = compare(sub, column, node, false); err != nil {
			return nil, err
		}
		if negate {
			return q.WhereNotExists(sub), nil
		}

		return q.WhereExists(sub), nil
	}

	return compare(q, or(f.Column, f.Name), node, negate)
}

func lastSegment(name string) string { return name[strings.LastIndex(name, ".")+1:] }

// oppositeOp is each comparison's negation; sqlOp its SQL operator.
var (
	oppositeOp = map[string]string{"eq": "ne", "ne": "eq", "lt": "gte", "lte": "gt", "gt": "lte", "gte": "lt"}
	sqlOp      = map[string]string{"eq": "=", "ne": "!=", "lt": "<", "lte": "<=", "gt": ">", "gte": ">="}
)

// compare adds column op value, or its opposite.
func compare(q *db.Query, column string, node Where, negate bool) (*db.Query, error) {
	value := node.Value
	refuse := func(want string) error {
		return argsRefusal{fmt.Sprintf("where: %s %s takes %s.", node.Field, node.Op, want)}
	}
	switch node.Op {
	case "eq", "ne", "lt", "lte", "gt", "gte":
		if !scalar(value) {
			return nil, refuse("a string, number or boolean")
		}
		op := node.Op
		if negate {
			op = oppositeOp[op]
		}
		// A row without a value is not equal to it either, and what "not
		// lt" negates (lt) never matched it: both keep the row.
		if op == "ne" || (negate && node.Op != "ne") {
			return orNull(q, column, func(g *db.Query) *db.Query { return g.Where(column, sqlOp[op], value) }), nil
		}

		return q.Where(column, sqlOp[op], value), nil
	case "between":
		pair, ok := value.([]any)
		if !ok || len(pair) != 2 || !scalar(pair[0]) || !scalar(pair[1]) {
			return nil, refuse("[low, high]")
		}
		if negate {
			return orNull(q, column, func(g *db.Query) *db.Query {
				return g.WhereGroup(func(g *db.Query) *db.Query { return g.Where(column, "<", pair[0]).OrWhere(column, ">", pair[1]) })
			}), nil
		}

		return q.WhereBetween(column, pair[0], pair[1]), nil
	case "in":
		list, ok := value.([]any)
		if !ok || len(list) == 0 || len(list) > 1000 || slices.ContainsFunc(list, func(v any) bool { return !scalar(v) }) {
			return nil, refuse("a list of 1 to 1000 values")
		}
		if negate {
			return orNull(q, column, func(g *db.Query) *db.Query { return g.WhereNotIn(column, list) }), nil
		}

		return q.WhereIn(column, list), nil
	case "contains", "starts_with":
		text, ok := value.(string)
		if !ok || text == "" {
			return nil, refuse("a non-empty string")
		}
		pattern := escapeLike(text) + "%"
		if node.Op == "contains" {
			pattern = "%" + pattern
		}
		if negate {
			return orNull(q, column, func(g *db.Query) *db.Query { return like(g, column, pattern, true) }), nil
		}

		return like(q, column, pattern, false), nil
	}
	// null
	isNull, ok := value.(bool)
	if !ok {
		return nil, refuse("true (is null) or false (is not null)")
	}
	if isNull != negate {
		return q.WhereNull(column), nil
	}

	return q.WhereNotNull(column), nil
}

// orNull is cond, or column without a value: SQL's NULL fails every
// comparison, and "not this" means a row with nothing in it too.
func orNull(q *db.Query, column string, cond func(*db.Query) *db.Query) *db.Query {
	return q.WhereGroup(func(g *db.Query) *db.Query {
		return cond(g).OrWhereGroup(func(n *db.Query) *db.Query { return n.WhereNull(column) })
	})
}

func scalar(v any) bool {
	switch v.(type) {
	case string, float64, bool, json.Number, int, int64:
		return true
	}

	return false
}

// escapeLike keeps %, _ and the escape character literal, under like's
// ESCAPE '!': the agent's text is text, not a pattern.
func escapeLike(text string) string {
	return strings.NewReplacer("!", "!!", "%", "!%", "_", "!_").Replace(text)
}

// like is column (not) LIKE an escaped pattern, ignoring case as
// db.Query.WhereLike does on each dialect; the db builder has no ESCAPE, so
// this writes it. column is a Fields column, the package's, never the
// agent's.
func like(q *db.Query, column, pattern string, not bool) *db.Query {
	op := " like "
	if not {
		op = " not like "
	}

	return q.WhereGroupOn(func(conn *db.DB, g *db.Query) *db.Query {
		switch conn.Dialect() {
		case db.Postgres:
			return g.WhereRaw(column+"::text"+strings.Replace(op, "like", "ilike", 1)+"? escape '!'", pattern)
		case db.MySQL, db.MariaDB:
			return g.WhereRaw("lower("+column+")"+op+"lower(?) escape '!'", pattern)
		}

		return g.WhereRaw(column+op+"? escape '!'", pattern)
	})
}

// Project is value as JSON with only the keys fields names; a dotted key
// ("variants.sku") reaches into nested objects and into each element of a
// list. No fields is all of value.
func Project(value any, fields []string) (any, error) {
	raw, err := json.Marshal(value)
	if err != nil {
		return nil, err
	}
	if len(fields) == 0 {
		return json.RawMessage(raw), nil
	}
	var tree any
	decoder := json.NewDecoder(bytes.NewReader(raw))
	decoder.UseNumber() // a 64-bit id stays exact
	if err := decoder.Decode(&tree); err != nil {
		return nil, err
	}
	paths := make([][]string, len(fields))
	for i, f := range fields {
		paths[i] = strings.Split(f, ".")
	}

	return keep(tree, paths), nil
}

func keep(node any, paths [][]string) any {
	switch v := node.(type) {
	case []any:
		out := make([]any, len(v))
		for i, item := range v {
			out[i] = keep(item, paths)
		}

		return out
	case map[string]any:
		out := map[string]any{}
		nested := map[string][][]string{}
		for _, path := range paths {
			child, ok := v[path[0]]
			if !ok {
				continue
			}
			if len(path) == 1 {
				out[path[0]] = child
				delete(nested, path[0])

				continue
			}
			if _, whole := out[path[0]]; !whole {
				nested[path[0]] = append(nested[path[0]], path[1:])
			}
		}
		for key, rest := range nested {
			if _, whole := out[key]; !whole {
				out[key] = keep(v[key], rest)
			}
		}

		return out
	}

	return node
}

// describeFields is the lines describe prints for an operation's fields.
func describeFields(fs Fields) string {
	if len(fs) == 0 {
		return ""
	}
	lines := []string{}
	for _, f := range fs {
		line := "   *   " + f.Name + " (" + or(f.Type, "string")
		if f.Related != nil {
			line += ", related: matches when any related row does; does not sort"
		}
		line += ")"
		if f.Desc != "" {
			line += " " + f.Desc
		}
		lines = append(lines, line)
	}

	return "\n   * Fields for where and sort:\n" + strings.Join(lines, "\n")
}
