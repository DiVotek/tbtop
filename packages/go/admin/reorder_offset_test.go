package admin_test

import (
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin"
)

// writesRows is fixedRows that records each Update's values by key.
type writesRows struct {
	fixedRows
	written map[any]any
}

func (d writesRows) Update(_ *admin.Ctx, _ any, key any, values admin.Row) error {
	d.written[key] = values["sort"]

	return nil
}

// A reorder on page 2 used to write 0..n-1, the same positions as page 1's, so
// the two pages' rows interleaved. The client sends the page's offset and the
// server writes offset + index.
func TestAReorderOnALaterPageWritesAfterThePreviousPages(t *testing.T) {
	rows := writesRows{fixedRows: fixedRows{{"id": 1}, {"id": 2}}, written: map[any]any{}}
	panel := &admin.Panel{Prefix: "/admin", AllowGuests: true, Pages: []*admin.Page{{
		Path: "posts", Title: "Posts",
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Table("posts").Driver(rows).
				Query(func(*admin.Ctx) (any, error) { return nil, nil }).
				Columns(admin.Col("title")).Reorderable("sort"), nil
		},
	}}}
	client := install(t, panel)

	client.PostJSON("/admin/posts/tables/posts/reorder", map[string]any{"ids": []any{2, 1}, "offset": -1}).AssertStatus(422)
	client.PostJSON("/admin/posts/tables/posts/reorder", map[string]any{"ids": []any{2, 1}, "offset": 25}).AssertOK()
	if rows.written[float64(2)] != 25 || rows.written[float64(1)] != 26 {
		t.Fatalf("written = %v, want 2 → 25 and 1 → 26", rows.written)
	}
}
