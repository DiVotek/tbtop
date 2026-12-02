package panel

import (
	"strings"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/db"
)

var timezones = []admin.Choice{
	{Value: "Europe/Kyiv", Label: "Kyiv (UTC+2)"},
	{Value: "Europe/Berlin", Label: "Berlin (UTC+1)"},
	{Value: "America/New_York", Label: "New York (UTC-5)"},
	{Value: "Asia/Tokyo", Label: "Tokyo (UTC+9)"},
}

// relationDemoPage is an async relation, an async select over a non-database
// source, and a multiple async select.
func relationDemoPage() *admin.Page {
	return &admin.Page{
		Path:  "relation-demo",
		Title: "Relation field demo",
		Nav:   &admin.NavEntry{Group: "System", Section: "demos", Label: "Relation field demo", Order: 98, Icon: "globe"},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Stack(
				s.DisplayText("Async relation field").Variant("heading"),
				s.Form("relationDemo",
					s.Relation("author_id").Label("Author").LabelKey("name").Searchable().
						Query(func(*admin.Ctx, map[string]string) (any, error) { return db.Table("users").OrderBy("name"), nil }).
						Rules("nullable", "exists:users,id"),
					s.ActionsRow(s.Action("save").Label("Save").Color("primary").Submit()),
				).Record(map[string]any{"author_id": nil}).OnSubmit(func(ctx *admin.ActionCtx) (admin.Outcome, error) {
					return admin.NewEffects().Notify("Selected author id: " + formValue(ctx, "author_id")), nil
				}),

				s.DisplayText("Async select over a non-database source").Variant("heading"),
				s.Form("selectQueryDemo",
					// Filtering and the result cap belong to the closure: nothing trims on its behalf.
					s.Select("timezone").Label("Timezone").
						Query(func(_ *admin.Ctx, _ map[string]string, search string) ([]admin.Choice, error) {
							out := []admin.Choice{}
							for _, zone := range timezones {
								if strings.Contains(strings.ToLower(zone.Label), strings.ToLower(search)) {
									out = append(out, zone)
								}
							}

							return out, nil
						}).
						Rules("nullable", "string"),
					s.ActionsRow(s.Action("saveTimezone").Label("Save").Color("primary").Submit()),
				).Record(map[string]any{"timezone": "Europe/Kyiv"}).OnSubmit(func(ctx *admin.ActionCtx) (admin.Outcome, error) {
					return admin.NewEffects().Notify("Selected timezone: " + formValue(ctx, "timezone")), nil
				}),

				s.DisplayText("Async multiple select").Variant("heading"),
				s.Form("selectMultiQueryDemo",
					// A multiple select resolves its whole stored list in one request.
					s.Select("authors").Label("Authors").Multiple().
						Query(func(ctx *admin.Ctx, _ map[string]string, search string) ([]admin.Choice, error) {
							users := db.Table("users").OrderBy("name").Limit(10)
							if search != "" {
								users = users.Where("name", "like", "%"+search+"%")
							}
							type user struct {
								ID   int64  `db:"id"`
								Name string `db:"name"`
							}
							rows, err := users.Get[user](ctx)
							out := []admin.Choice{}
							for _, row := range rows {
								out = append(out, admin.Choice{Value: admin.ToString(row.ID), Label: row.Name})
							}

							return out, err
						}).
						Rules("nullable", "array"),
					s.ActionsRow(s.Action("saveAuthors").Label("Save").Color("primary").Submit()),
				).Record(map[string]any{"authors": []any{"1", "2"}}).OnSubmit(func(ctx *admin.ActionCtx) (admin.Outcome, error) {
					picked := []string{}
					list, _ := ctx.Form["authors"].([]any)
					for _, id := range list {
						picked = append(picked, admin.ToString(id))
					}

					return admin.NewEffects().Notify("Selected authors: " + strings.Join(picked, ", ")), nil
				}),
			), nil
		},
	}
}

// reorderablePostsPage drags rows to persist sort_order.
func reorderablePostsPage() *admin.Page {
	return &admin.Page{
		Path:  "reorderable-posts",
		Title: "Reorderable posts",
		Nav:   &admin.NavEntry{Group: "Content", Label: "Reorderable posts", Order: 2, Icon: "list"},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Stack(
				s.Table("posts").Source(admin.TableSource{Table: "posts"}).Columns(
					// A formatted key column: rows stay identified by `_key`.
					admin.Col("id").Label("ID").FormatUsing(func(value any, _ admin.Row) any { return "#" + admin.ToString(value) }),
					admin.Col("title").Label("Title").Kind("text").Translatable(),
					admin.Col("views").Label("Views").Number().Sortable().Align("right"),
				).Reorderable("sort_order").Paginate(50, 25, 50, 100).
					Query(func(*admin.Ctx) (any, error) { return db.Table("posts").WhereNull("deleted_at"), nil }),
			), nil
		},
	}
}
