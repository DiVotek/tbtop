package admin

import (
	"errors"
	"fmt"
)

// RecordFunc is the body of a record action: nil effects fall back to the action's default tail.
type RecordFunc func(ctx *ActionCtx) (*Effects, error)

func withTail(fn RecordFunc, tail func() *Effects) ActionHandler {
	return func(ctx *ActionCtx) (Outcome, error) {
		effects, err := fn(ctx)
		if err != nil {
			return nil, err
		}
		if effects != nil {
			return effects, nil
		}

		return tail(), nil
	}
}

// RecordAction is a single-row server action with a default "Done" notify and refresh.
func (s *S) RecordAction(name string, using RecordFunc, tail ...func() *Effects) *ActionBuilder {
	return s.Action(name).Handle(withTail(using, s.tailOr(tail, "action.done")), NeedRow)
}

// BulkRecordAction is a bulk server action; an empty selection notifies and skips the closure.
func (s *S) BulkRecordAction(name string, using RecordFunc, tail ...func() *Effects) *ActionBuilder {
	wrapped := withTail(using, s.tailOr(tail, "action.done"))

	return s.Action(name).Handle(func(ctx *ActionCtx) (Outcome, error) {
		if len(ctx.Selection) == 0 && !ctx.AllMatching {
			return NewEffects().Notify(ctx.Trans("table.nothing_selected"), "warning"), nil
		}

		return wrapped(ctx)
	}, NeedSelection)
}

func (s *S) tailOr(tail []func() *Effects, key string) func() *Effects {
	if len(tail) > 0 && tail[0] != nil {
		return tail[0]
	}

	return func() *Effects { return NewEffects().Notify(s.trans(key)).RefreshTable() }
}

// formWithActions appends the inner actions to a form as an actions row.
func (s *S) formWithActions(form *FormBuilder, actions ...*ActionBuilder) *FormBuilder {
	form.children = append(form.children, s.ActionsRow(actions...))

	return form
}

// CreateOpts configures CreateAction.
type CreateOpts struct {
	Form          *FormBuilder
	Store         RecordFunc
	DefaultRecord map[string]any
	Name, Title   string
}

// CreateAction is create-in-modal: the form plus Create and Cancel.
func (s *S) CreateAction(opts CreateOpts) *ActionBuilder {
	name := orDefault([]string{opts.Name}, "create")
	record := opts.DefaultRecord
	if record == nil {
		record = map[string]any{}
	}
	opts.Form.Record(record)
	tail := func() *Effects {
		return NewEffects().Notify(s.trans("entity.create.success")).CloseModal().RefreshTable()
	}
	store := s.Action(name+"Store").Label(s.trans("action.create")).Color("primary").
		Handle(withTail(opts.Store, tail), NeedForm)
	cancel := s.CloseButton(name+"Cancel", s.trans("action.cancel"))

	return s.Action(name).Label(s.trans("action.create")).
		Modal(orDefault([]string{opts.Title}, s.trans("create.title")), s.formWithActions(opts.Form, store, cancel))
}

// EditOpts configures EditAction.
type EditOpts struct {
	Form                  *FormBuilder
	Load                  ModalQuery
	Save                  RecordFunc
	Name, Title, SaveName string
}

// EditAction is edit-in-modal, preloaded per row by Load.
func (s *S) EditAction(opts EditOpts) *ActionBuilder {
	name := orDefault([]string{opts.Name}, "edit")
	tail := func() *Effects {
		return NewEffects().Notify(s.trans("entity.update.success")).CloseModal().RefreshTable()
	}
	save := s.Action(orDefault([]string{opts.SaveName}, name+"Save")).Label(s.trans("action.save")).Color("primary").
		Handle(withTail(opts.Save, tail), NeedRow, NeedForm)
	cancel := s.CloseButton(name+"Cancel", s.trans("action.cancel"))

	return s.Action(name).Label(s.trans("action.edit")).
		Modal(orDefault([]string{opts.Title}, s.trans("edit.title")), s.formWithActions(opts.Form, save, cancel)).
		Query(opts.Load, NeedRow)
}

// ViewOpts configures ViewAction.
type ViewOpts struct {
	Load        ModalQuery
	Body        Node
	Name, Title string
}

// ViewAction is a read-only detail modal; DisplayValue(nil).Field(...) nodes read the loaded data.
func (s *S) ViewAction(opts ViewOpts) *ActionBuilder {
	name := orDefault([]string{opts.Name}, "view")
	body := s.Stack(opts.Body, s.ActionsRow(s.CloseButton(name+"Close", s.trans("action.close"))))

	return s.Action(name).Label(s.trans("action.view")).Modal(orDefault([]string{opts.Title}, s.trans("view.title")), body).Query(opts.Load, NeedRow)
}

// DeleteAction is a confirmed, danger-styled delete of the clicked row.
func (s *S) DeleteAction(using RecordFunc, name ...string) *ActionBuilder {
	tail := func() *Effects { return NewEffects().Notify(s.trans("delete.notify.success")).RefreshTable() }

	return s.RecordAction(orDefault(name, "delete"), using, tail).
		Label(s.trans("action.delete")).Color("danger").
		Confirm(s.trans("delete.confirm.title"), s.trans("delete.confirm.body"))
}

// BulkDeleteAction is a confirmed delete of the selection.
func (s *S) BulkDeleteAction(using RecordFunc, name ...string) *ActionBuilder {
	tail := func() *Effects { return NewEffects().Notify(s.trans("delete.notify.bulk_success")).RefreshTable() }

	return s.BulkRecordAction(orDefault(name, "delete"), using, tail).
		Label(s.trans("action.delete_selected")).Color("danger").
		Confirm(s.trans("delete.confirm.bulk_title"), s.trans("delete.confirm.body"))
}

// ReplicateAction clones the clicked row; no auto-redirect.
func (s *S) ReplicateAction(using RecordFunc, name ...string) *ActionBuilder {
	tail := func() *Effects { return NewEffects().Notify(s.trans("replicate.notify.success")).RefreshTable() }

	return s.RecordAction(orDefault(name, "replicate"), using, tail).Label(s.trans("action.replicate"))
}

// SaveAction is a form footer Save (mod+s) that submits the enclosing form.
func (s *S) SaveAction(label ...string) *ActionBuilder {
	return s.Action("save").Label(orDefault(label, s.trans("action.save"))).Color("primary").Keybinding("mod+s").Submit()
}

// SaveCancel is a Save/…/Cancel footer row.
func (s *S) SaveCancel(cancelURL string, extra ...*ActionBuilder) *RawNode {
	actions := append([]*ActionBuilder{s.SaveAction()}, extra...)

	return s.ActionsRow(append(actions, s.Action("cancel").Label(s.trans("action.cancel")).URL(cancelURL))...)
}

// Export formats.
const (
	ExportCSV  = "csv"
	ExportXLSX = "xlsx"
)

// ExportHandler is the client handler the export dialog registers under.
const ExportHandler = "tbtop.export"

// ExportOpts configures ExportAction.
type ExportOpts struct {
	// Formats offered, the first preselected (default csv, xlsx).
	Formats []string
	// Filename without extension; defaults to the table name and date.
	Filename string
	// MaxRows refuses a larger export (default 50 000).
	MaxRows int
	Name    string
}

// ExportAction is a header or bulk action that downloads the table's rows as CSV or XLSX.
func (s *S) ExportAction(opts ExportOpts) *ActionBuilder {
	formats := opts.Formats
	if formats == nil {
		formats = []string{ExportCSV, ExportXLSX}
	}
	if len(formats) == 0 {
		panic("admin: ExportAction needs at least one format")
	}
	maxRows := opts.MaxRows
	if maxRows == 0 {
		maxRows = 50000
	}
	if maxRows < 1 {
		panic("admin: ExportAction MaxRows must be at least 1")
	}
	params := map[string]any{"formats": formats, "maxRows": maxRows}
	if opts.Filename != "" {
		params["filename"] = opts.Filename
	}

	return s.Action(orDefault([]string{opts.Name}, "export")).Label(s.trans("action.export")).Custom(ExportHandler, params)
}

// SoftDeleteDriver is what soft deletes need from the host: the three scopes and restore/forceDelete by key.
type SoftDeleteDriver interface {
	Active(ctx *Ctx, query any) (any, error)
	Trashed(ctx *Ctx, query any) (any, error)
	WithTrashed(ctx *Ctx, query any) (any, error)
	Restore(ctx *Ctx, keys []any) error
	ForceDelete(ctx *Ctx, keys []any) error
}

// trashedInScope narrows keys to the trashed rows of the table holding action,
// read through that table's query: a key from the request outside its scope,
// or a row that is not in the trash, never reaches the driver.
func (s *S) trashedInScope(ctx *ActionCtx, action *ActionBuilder, driver SoftDeleteDriver, keys []any, bulk bool) ([]any, error) {
	table := holdingTable(s, ctx.Ctx, action, bulk, func(t *TableBuilder) bool { return t.QueryClosure() != nil })
	if table == nil {
		return nil, notFound("Action \"" + action.name + "\" belongs to no table on this page.")
	}
	if len(keys) == 0 {
		return nil, nil
	}
	query, err := table.QueryClosure()(ctx.Ctx)
	if err != nil {
		return nil, err
	}
	rows := ctx.panel.driver(table)

	return readTrashedKeys(ctx.Ctx, driver, trashedRead{rows: rows, query: query, key: rows.KeyName()}, keys)
}

// trashedRead is where readTrashedKeys looks: a base query, the driver that reads it
// and the key column.
type trashedRead struct {
	rows  QueryDriver
	query any
	key   string
}

// readTrashedKeys is keys narrowed to the trashed rows of in.query.
func readTrashedKeys(ctx *Ctx, driver SoftDeleteDriver, in trashedRead, keys []any) ([]any, error) {
	query, err := driver.Trashed(ctx, in.query)
	if err != nil {
		return nil, err
	}
	if query, err = in.rows.Where(query, Clause{Target: Target{Field: in.key}, Op: "in", Value: keys}); err != nil {
		return nil, err
	}
	found, err := in.rows.Rows(ctx, query, Window{Select: []Target{{Field: in.key}}})
	if err != nil {
		return nil, err
	}
	out := make([]any, 0, len(found))
	for _, row := range found {
		if isKeyValue(row[in.key]) {
			out = append(out, row[in.key])
		}
	}

	return out, nil
}

// trashedRow runs fn on the clicked row when it is a trashed row in scope, else 404.
func (s *S) trashedRow(action **ActionBuilder, driver SoftDeleteDriver, fn func(*Ctx, []any) error) RecordFunc {
	return func(ctx *ActionCtx) (*Effects, error) {
		key := ctx.Key()
		if key == nil {
			return nil, errors.New("admin: no row key")
		}
		keys, err := s.trashedInScope(ctx, *action, driver, []any{key}, false)
		if err != nil {
			return nil, err
		}
		if len(keys) == 0 {
			return nil, notFound("No trashed record with this key in the table.")
		}

		return nil, fn(ctx.Ctx, keys)
	}
}

// trashedSelection runs fn on the selection's trashed rows in scope; the rest is skipped.
func (s *S) trashedSelection(action **ActionBuilder, driver SoftDeleteDriver, fn func(*Ctx, []any) error) RecordFunc {
	return func(ctx *ActionCtx) (*Effects, error) {
		keys, err := s.trashedInScope(ctx, *action, driver, ctx.Selection, true)
		if err != nil || len(keys) == 0 {
			return nil, err
		}

		return nil, fn(ctx.Ctx, keys)
	}
}

// RestoreAction restores a trashed row of the table holding it, inside the table's scope.
func (s *S) RestoreAction(driver SoftDeleteDriver) *ActionBuilder {
	tail := func() *Effects { return NewEffects().Notify(s.trans("restore.notify.success")).RefreshTable() }
	var a *ActionBuilder
	a = s.RecordAction("restore", s.trashedRow(&a, driver, driver.Restore), tail).Label(s.trans("action.restore")).Color("gray")

	return a
}

// BulkRestoreAction restores the selection's trashed rows inside the table's scope.
func (s *S) BulkRestoreAction(driver SoftDeleteDriver) *ActionBuilder {
	tail := func() *Effects { return NewEffects().Notify(s.trans("restore.notify.bulk_success")).RefreshTable() }
	var a *ActionBuilder
	a = s.BulkRecordAction("restoreSelected", s.trashedSelection(&a, driver, driver.Restore), tail).Label(s.trans("action.restore")).Color("gray")

	return a
}

// ForceDeleteAction permanently deletes a trashed row of the table holding it, inside
// the table's scope; a live row is a 404.
func (s *S) ForceDeleteAction(driver SoftDeleteDriver) *ActionBuilder {
	tail := func() *Effects { return NewEffects().Notify(s.trans("force_delete.notify.success")).RefreshTable() }
	var a *ActionBuilder
	a = s.confirmForce(s.RecordAction("forceDelete", s.trashedRow(&a, driver, driver.ForceDelete), tail))

	return a
}

// BulkForceDeleteAction permanently deletes the selection's trashed rows inside the
// table's scope; live rows are skipped.
func (s *S) BulkForceDeleteAction(driver SoftDeleteDriver) *ActionBuilder {
	tail := func() *Effects {
		return NewEffects().Notify(s.trans("force_delete.notify.bulk_success")).RefreshTable()
	}
	var a *ActionBuilder
	a = s.confirmForce(s.BulkRecordAction("forceDeleteSelected", s.trashedSelection(&a, driver, driver.ForceDelete), tail))

	return a
}

func (s *S) confirmForce(a *ActionBuilder) *ActionBuilder {
	return a.Label(s.trans("action.force_delete")).Color("danger").
		Confirm(s.trans("force_delete.confirm.title"), s.trans("force_delete.confirm.body"))
}

// DeletedAtColumn is a SoftDeleteDriver that names its deleted-at column
// (SQLSoftDeletes does): SoftDeletes then shows restore and force delete only on
// trashed rows, each row carrying `_trashed`.
type DeletedAtColumn interface {
	DeletedAtColumn() string
}

// SoftDeletes prepends Active / Trashed / All tabs and appends restore and force-delete
// row and bulk actions; call it after the table's own Tabs, RowActions and BulkActions.
// With a driver that is a DeletedAtColumn the row actions show only on trashed rows;
// with any other they show on live rows too, where the server refuses them.
func (s *S) SoftDeletes(table *TableBuilder, driver SoftDeleteDriver) *TableBuilder {
	if driver == nil {
		panic(fmt.Sprintf("admin: SoftDeletes on table %q needs a driver", table.name))
	}
	tabs := []*Tab{
		NewTab("active").Label(s.trans("table.tabs.active")).Query(driver.Active),
		NewTab("trashed").Label(s.trans("table.tabs.trashed")).Query(driver.Trashed),
		NewTab("withTrashed").Label(s.trans("table.tabs.all")).Query(driver.WithTrashed),
	}
	table.Tabs(append(tabs, table.tabs...)...)
	restore, forceDelete := s.RestoreAction(driver), s.ForceDeleteAction(driver)
	if named, ok := driver.(DeletedAtColumn); ok && named.DeletedAtColumn() != "" {
		table.trashedColumn = named.DeletedAtColumn()
		onlyTrashed := CondNot(CondTruthy("_trashed"))
		restore.HiddenIf(onlyTrashed)
		forceDelete.HiddenIf(onlyTrashed)
	}
	rowActions := append(nodeList(table.opts["rowActions"]), restore, forceDelete)
	bulkActions := append(nodeList(table.opts["bulkActions"]), s.BulkRestoreAction(driver), s.BulkForceDeleteAction(driver))

	return table.RowActions(rowActions...).BulkActions(bulkActions...)
}
