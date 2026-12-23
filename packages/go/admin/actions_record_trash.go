package admin

import (
	"fmt"

	db "go.laravel.com/db"
)

/* Restore and force delete of one record outside a table, such as from the
record's own page. The page binds the key of the record it loaded, under its
own checks, so no key comes from the request; the action still acts only when
that record is in the trash. */

// RecordSource is a SoftDeleteDriver that can read its rows on its own, which the
// record actions need to check that their record is in the trash. SQLSoftDeletes is one.
type RecordSource interface {
	// RecordQuery is the base query of every row, trashed or not.
	RecordQuery(ctx *Ctx) (any, error)
	// RecordKey is the key column.
	RecordKey() string
}

// RecordQuery implements RecordSource.
func (s SQLSoftDeletes) RecordQuery(*Ctx) (any, error) { return db.Table(s.Table), nil }

// RecordKey implements RecordSource.
func (s SQLSoftDeletes) RecordKey() string { return s.key() }

// RestoreRecordAction restores the record with key, bound by the page that loaded
// it; a record that is not in the trash is a 404. The driver must be a RecordSource.
// tail replaces the default notify.
func (s *S) RestoreRecordAction(driver SoftDeleteDriver, key any, tail ...func() *Effects) *ActionBuilder {
	run := s.trashedRecord("RestoreRecordAction", driver, key, driver.Restore)
	done := s.tailOr(tail, "restore.notify.success")

	return s.Action("restore").Handle(withTail(run, done)).Label(s.trans("action.restore")).Color("gray")
}

// ForceDeleteRecordAction permanently deletes the record with key, bound by the page
// that loaded it; a record that is not in the trash is a 404. The driver must be a
// RecordSource. tail replaces the default notify (a redirect away, say).
func (s *S) ForceDeleteRecordAction(driver SoftDeleteDriver, key any, tail ...func() *Effects) *ActionBuilder {
	run := s.trashedRecord("ForceDeleteRecordAction", driver, key, driver.ForceDelete)
	done := s.tailOr(tail, "force_delete.notify.success")

	return s.confirmForce(s.Action("forceDelete").Handle(withTail(run, done)))
}

func (s *S) trashedRecord(builder string, driver SoftDeleteDriver, key any, fn func(*Ctx, []any) error) RecordFunc {
	source, ok := driver.(RecordSource)
	if !ok {
		panic(fmt.Sprintf("admin: %s needs a driver that is a RecordSource, got %T", builder, driver))
	}
	if !isKeyValue(key) {
		panic(fmt.Sprintf("admin: %s needs the record's key, got %v", builder, key))
	}

	return func(ctx *ActionCtx) (*Effects, error) {
		query, err := source.RecordQuery(ctx.Ctx)
		if err != nil {
			return nil, err
		}
		in := trashedRead{rows: ctx.panel.driver(nil), query: query, key: source.RecordKey()}
		keys, err := readTrashedKeys(ctx.Ctx, driver, in, []any{key})
		if err != nil {
			return nil, err
		}
		if len(keys) == 0 {
			return nil, notFound("The record is not in the trash.")
		}

		return nil, fn(ctx.Ctx, keys)
	}
}
