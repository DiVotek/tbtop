package panel

import (
	"slices"
	"strings"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/db"
	"go.laravel.com/model"

	"app/models"
)

var timezones = []admin.Choice{
	{Value: "Europe/Kyiv", Label: "Kyiv (UTC+2)"},
	{Value: "Europe/Berlin", Label: "Berlin (UTC+1)"},
	{Value: "America/New_York", Label: "New York (UTC-5)"},
	{Value: "Asia/Tokyo", Label: "Tokyo (UTC+9)"},
}

type authorPick struct {
	AuthorID *int64 `json:"author_id"`
}

type timezonePick struct {
	Timezone *string `json:"timezone"`
}

type authorsPick struct {
	Authors []int64 `json:"authors"`
}

// relationDemoPage is a relation and a multiple select read From the users
// query, and an async select over a non-database source.
func relationDemoPage() *admin.Page {
	return &admin.Page{
		Path:  "relation-demo",
		Title: "Relation field demo",
		Nav:   &admin.NavEntry{Group: "System", Section: "demos", Label: "Relation field demo", Order: 98, Icon: "globe"},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Stack(
				s.DisplayText("Async relation field").Variant("heading"),
				s.FormFor[authorPick]("relationDemo",
					// From also rejects a key the query does not return.
					s.Relation("author_id").Label("Author").Searchable().From(model.Query[models.User](), "name"),
					s.ActionsRow(s.Action("save").Label("Save").Color("primary").Submit()),
				).Record(authorPick{}).OnSubmit(func(_ *admin.ActionCtx, in authorPick) (admin.Outcome, error) {
					return admin.NewEffects().Notify("Selected author id: " + orDash(in.AuthorID)), nil
				}),

				s.DisplayText("Async select over a non-database source").Variant("heading"),
				s.FormFor[timezonePick]("selectQueryDemo",
					// Filtering and the result cap belong to the closure: nothing trims on its behalf.
					s.Select("timezone").Label("Timezone").Search(searchTimezones).Rules("nullable", "string"),
					s.ActionsRow(s.Action("saveTimezone").Label("Save").Color("primary").Submit()),
				).Record(map[string]any{"timezone": "Europe/Kyiv"}).OnSubmit(func(_ *admin.ActionCtx, in timezonePick) (admin.Outcome, error) {
					return admin.NewEffects().Notify("Selected timezone: " + orDash(in.Timezone)), nil
				}),

				s.DisplayText("Async multiple select").Variant("heading"),
				s.FormFor[authorsPick]("selectMultiQueryDemo",
					// A multiple select resolves its whole stored list in one request.
					s.Select("authors").Label("Authors").Multiple().SearchLimit(10).
						From(model.Query[models.User](), "name"),
					s.ActionsRow(s.Action("saveAuthors").Label("Save").Color("primary").Submit()),
				).Record(authorsPick{Authors: []int64{1, 2}}).OnSubmit(func(_ *admin.ActionCtx, in authorsPick) (admin.Outcome, error) {
					picked := []string{}
					for _, id := range in.Authors {
						picked = append(picked, admin.ToString(id))
					}

					return admin.NewEffects().Notify("Selected authors: " + strings.Join(picked, ", ")), nil
				}),
			), nil
		},
	}
}

// searchTimezones answers a term, or the stored keys the client labels.
func searchTimezones(_ *admin.Ctx, lookup admin.Lookup) ([]admin.Choice, error) {
	out := []admin.Choice{}
	for _, zone := range timezones {
		if lookup.Keys != nil {
			if slices.Contains(lookup.Keys, admin.ToString(zone.Value)) {
				out = append(out, zone)
			}

			continue
		}
		if strings.Contains(strings.ToLower(zone.Label), strings.ToLower(lookup.Search)) {
			out = append(out, zone)
		}
	}

	return out, nil
}

// orDash is a picked value as text, "—" when none.
func orDash[V any](v *V) string {
	if v == nil {
		return "—"
	}

	return admin.ToString(*v)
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
