package admin

import (
	"fmt"
	"net/http"
	"net/url"
)

func tableEndpoints() []endpoint {
	return []endpoint{
		{method: http.MethodGet, pattern: []string{"tables", ":name"}, run: tableData},
		{method: http.MethodPost, pattern: []string{"cells", ":table", ":column"}, run: saveCell},
		{method: http.MethodPost, pattern: []string{"tables", ":name", "reorder"}, run: reorder},
		{method: http.MethodPost, pattern: []string{"tables", ":table", "filters", ":field", "options"}, run: filterOptions},
	}
}

func (c *endpointCtx) table(name string) (*TableBuilder, error) {
	table, ok := c.res.s.ReachableTable(c.ctx(), name)
	if !ok {
		return nil, notFound(fmt.Sprintf("Table %q not found on this page.", name))
	}

	return table, nil
}

func (c *endpointCtx) step(table *TableBuilder, params map[string]any) tableStep {
	return tableStep{ctx: c.ctx(), table: table, params: params, driver: c.panel.driver(table)}
}

// queryParams is the query string parsed PHP-style and trimmed.
func (c *endpointCtx) queryParams(values url.Values) map[string]any {
	return c.panel.trim(phpQuery(values))
}

// tableData is GET tables/{name}: one page of projected rows, plus tab counts.
func tableData(c *endpointCtx) (any, error) {
	table, err := c.table(c.arg(0))
	if err != nil {
		return nil, err
	}
	page, err := runTable(c.step(table, c.queryParams(c.r.URL.Query())))
	if err != nil {
		return nil, err
	}

	return map[string]any{"data": page.wire()}, nil
}

// saveCell is POST cells/{table}/{column}: validate one cell, find its row in the
// table's scope, run OnSave. Nil effects refresh the table.
func saveCell(c *endpointCtx) (any, error) {
	table, err := c.table(c.arg(0))
	if err != nil {
		return nil, err
	}
	name := c.arg(1)
	var column *Column
	for _, col := range table.VisibleLeafColumns(c.ctx()) {
		if col.Name() == name && col.IsEditable() {
			column = col
		}
	}
	if column == nil || column.SaveClosure() == nil {
		return nil, notFound(fmt.Sprintf("Column %q is not editable on table %q.", name, table.Name()))
	}
	payload := bag(c.body()["payload"])
	value := payload["value"]
	rules := map[string][]string{}
	if editRules := column.cellRules(); len(editRules) > 0 {
		rules[name] = editRules
	}
	attributes := map[string]string{}
	if label := column.LabelText(); label != "" {
		attributes[name] = label
	}
	fr := formRules{rules: rules, attributes: attributes, hostRules: c.panel.hostRules()}
	data, err := c.validated(bag(EmptyToNull(map[string]any{name: value})), fr)
	if err != nil {
		return nil, err
	}
	if len(rules) > 0 {
		value = data[name]
	}
	st := c.step(table, nil)
	row, err := c.findRow(st, payload["id"])
	if err != nil {
		return nil, err
	}
	actx := c.baseActionCtx(map[string]any{"row": row})
	effects, err := column.SaveClosure()(actx, row, value)
	if err != nil {
		return nil, err
	}

	return effectsBody(effectsOrNil(effects), NewEffects().RefreshTable(table.Name())), nil
}

func effectsOrNil(e *Effects) Outcome {
	if e == nil {
		return nil
	}

	return e
}

// findRow is the row with this key inside the table's scope.
func (c *endpointCtx) findRow(st tableStep, id any) (Row, error) {
	if !isKeyValue(id) {
		return nil, unprocessable("Missing record id.")
	}
	base, err := st.base()
	if err != nil {
		return nil, err
	}
	scoped, err := st.driver.Where(base, Clause{Target: Target{Field: st.driver.KeyName()}, Op: "=", Value: id})
	if err != nil {
		return nil, err
	}
	rows, err := st.driver.Rows(st.ctx, scoped, Window{Limit: 1, Records: true})
	if err != nil {
		return nil, err
	}
	if len(rows) == 0 {
		return nil, notFound("Record not found.")
	}

	return rows[0], nil
}

func isKeyValue(v any) bool {
	switch v.(type) {
	case string, float64, int, int64:
		return true
	}

	return false
}

// reorder is POST tables/{name}/reorder: ids checked against the scope, then the
// table's ReorderUsing or each id's position (the page offset plus its index)
// written to the column. The client sends offset = (page-1)*perPage, so a reorder
// on page 2 writes after page 1's positions instead of over them.
func reorder(c *endpointCtx) (any, error) {
	table, err := c.table(c.arg(0))
	if err != nil {
		return nil, err
	}
	column := table.ReorderColumn()
	if column == "" {
		return nil, unprocessable(fmt.Sprintf("Table %q is not reorderable.", table.Name()))
	}
	fr := formRules{rules: map[string][]string{
		"ids": {"required", "array", "min:1"}, "ids.*": {"required", "distinct"},
		"offset": {"sometimes", "integer", "min:0"},
	}}
	body, err := c.validated(c.body(), fr)
	if err != nil {
		return nil, err
	}
	list, _ := body["ids"].([]any)
	ids, distinct := keyIDs(list)
	st := c.step(table, nil)
	query, err := st.base()
	if err != nil {
		return nil, err
	}
	if err := checkReorderScope(st, query, ids, distinct, len(list)); err != nil {
		return nil, err
	}
	fallback := NewEffects().RefreshTable(table.Name())
	if using := table.ReorderClosure(); using != nil {
		effects, err := using(c.baseActionCtx(map[string]any{}), ids, query)
		if err != nil {
			return nil, err
		}

		return effectsBody(effectsOrNil(effects), fallback), nil
	}
	offset := reorderOffset(body["offset"])
	for index, id := range ids {
		if err := st.driver.Update(st.ctx, query, id, Row{column: offset + index}); err != nil {
			return nil, err
		}
	}

	return effectsBody(nil, fallback), nil
}

// keyIDs keeps the key-shaped ids of list, in order, and counts the distinct ones.
func keyIDs(list []any) ([]any, int) {
	ids := []any{}
	seen := map[string]bool{}
	for _, id := range list {
		if isKeyValue(id) {
			ids = append(ids, id)
			seen[phpString(id)] = true
		}
	}

	return ids, len(seen)
}

// reorderOffset is the validated offset as an int; absent is 0.
func reorderOffset(v any) int {
	n, ok := toFloat(v)
	if !ok {
		return 0
	}

	return int(n)
}

// checkReorderScope refuses a reorder unless every id is key-shaped, distinct and
// inside the table's scoped query.
func checkReorderScope(st tableStep, query any, ids []any, distinct, listed int) error {
	scoped, err := st.driver.Where(query, Clause{Target: Target{Field: st.driver.KeyName()}, Op: "in", Value: ids})
	if err != nil {
		return err
	}
	inScope, err := st.driver.Count(st.ctx, scoped)
	if err != nil {
		return err
	}
	if inScope != len(ids) || distinct != len(ids) || len(ids) != listed {
		return unprocessable("One or more ids are outside the table scope.")
	}

	return nil
}

// filterOptions is POST tables/{table}/filters/{field}/options: a Query-backed select filter.
func filterOptions(c *endpointCtx) (any, error) {
	table, ok := c.res.s.ReachableTable(c.ctx(), c.arg(0))
	var field *SelectField
	if ok {
		field = table.FindQueryableSelectFilter(c.arg(1))
	}
	if field == nil {
		return nil, notFound(fmt.Sprintf("Query-backed Select filter %q is not defined on table %q.", c.arg(1), c.arg(0)))
	}

	return respondOptions(c.ctx(), field, c.body())
}

// withBulkSelection resolves a bulk action's selection against its table: the checked
// keys, or with all every key matching the table's state (its query string replayed).
// Only a table whose bulk actions hold the action may scope it.
func (c *endpointCtx) withBulkSelection(name string, payload map[string]any, base *ActionCtx) (*ActionCtx, error) {
	bulk, ok := payload["bulk"].(map[string]any)
	tableName, _ := bulk["table"].(string)
	if !ok || tableName == "" {
		return base, nil
	}
	table, found := c.res.s.ReachableTable(c.ctx(), tableName)
	if !found || table.QueryClosure() == nil || !table.HasBulkAction(c.ctx(), name) {
		return base, nil
	}
	if bulk["all"] != true {
		return c.checkedSelection(table, base), nil
	}

	return c.allMatchingSelection(table, bulk, base)
}

// checkedSelection scopes the action's records to the checked keys.
func (c *endpointCtx) checkedSelection(table *TableBuilder, base *ActionCtx) *ActionCtx {
	driver := c.panel.driver(table)
	keyName := driver.KeyName()
	keys := base.Selection
	base.records = func() (any, error) {
		query, err := table.QueryClosure()(base.Ctx)
		if err != nil {
			return nil, err
		}

		return driver.Where(query, Clause{Target: Target{Field: keyName}, Op: "in", Value: keys})
	}

	return base
}

// allMatchingSelection selects every key matching the table's state, replayed from
// the bulk payload's query string without its paging.
func (c *endpointCtx) allMatchingSelection(table *TableBuilder, bulk map[string]any, base *ActionCtx) (*ActionCtx, error) {
	driver := c.panel.driver(table)
	keyName := driver.KeyName()
	params := map[string]any{}
	if raw, ok := bulk["query"].(string); ok && raw != "" {
		if values, err := url.ParseQuery(raw); err == nil {
			params = c.queryParams(values)
		}
	}
	delete(params, "page")
	delete(params, "perPage")
	st := c.step(table, params)
	records := func() (any, error) {
		query, err := st.base()
		if err != nil {
			return nil, err
		}

		return st.applyTableState(query)
	}
	query, err := records()
	if err != nil {
		return nil, err
	}
	rows, err := driver.Rows(c.ctx(), query, Window{Select: []Target{{Field: keyName}}})
	if err != nil {
		return nil, err
	}
	keys := []any{}
	for _, row := range rows {
		if isKeyValue(row[keyName]) {
			keys = append(keys, row[keyName])
		}
	}
	base.Selection = keys
	base.AllMatching = true
	base.records = records

	return base, nil
}
