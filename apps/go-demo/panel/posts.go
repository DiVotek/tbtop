package panel

import (
	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/date"
	"go.laravel.com/db"
)

var softDeletes = admin.SQLSoftDeletes{Table: "posts"}

func postsPage() *admin.Page {
	return &admin.Page{
		Path:  "posts",
		Title: "Posts",
		Nav: &admin.NavEntry{Label: "Posts", Icon: "file-text", Group: "Content", Order: 1,
			BadgeFn: func(ctx *admin.Ctx) (string, error) {
				count, err := db.Table("posts").WhereNull("deleted_at").Count(ctx)

				return admin.ToString(count), err
			}},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.SoftDeletes(postsTable(s), softDeletes), nil
		},
	}
}

func postsTable(s *admin.S) *admin.TableBuilder {
	return s.Table("posts").Source(admin.TableSource{Table: "posts"}).Columns(
		admin.Col("title").Label("Title").Translatable().Sortable().Searchable(),
		admin.Col("author").Label("Author").Sortable().Searchable().
			Related(admin.RelatedColumn{Relation: "author", Table: "users", Column: "name", ForeignKey: "author_id"}),
		admin.Col("published").Label("Published").Toggle().OnSave(savePublished),
		admin.Col("views").Label("Views").Number().Sortable().
			Summarize(admin.SummarySum("Total"), admin.SummaryAvg("Average")),
		admin.Col("published_at").Label("Published at").Date("Y-m-d").Sortable(),
	).
		Searchable("slug").
		Filters(
			s.Select("published").Label("Status").Options([]admin.Choice{
				admin.Opt("1", "Published"), admin.Opt("0", "Draft"),
			}),
		).
		Tabs(
			admin.NewTab("published").Label("Published").Count().
				Query(func(_ *admin.Ctx, q any) (any, error) { return q.(*db.Query).WhereEq("published", true), nil }),
		).
		DefaultSort("published_at", "desc").
		Selects("id").
		RecordURL(func(row admin.Row) string { return "/admin/posts/" + admin.ToString(row["id"]) + "/edit" }).
		HeaderActions(
			s.Action("createPost").Label("New post").Icon("plus").URL("/admin/posts/new"),
			s.ExportAction(admin.ExportOpts{Filename: "posts"}),
		).
		RowActions(s.DeleteAction(deletePost)).
		BulkActions(s.BulkDeleteAction(bulkDeletePosts, "delete-selected")).
		Query(func(*admin.Ctx) (any, error) { return db.Table("posts"), nil })
}

func savePublished(ctx *admin.ActionCtx, row admin.Row, value any) (*admin.Effects, error) {
	_, err := db.Table("posts").WhereEq("id", row["id"]).Update(ctx, db.Values{"published": value == true})

	return nil, err
}

// Deletes are soft: the Trashed tab restores or force-deletes them.
func deletePost(ctx *admin.ActionCtx) (*admin.Effects, error) {
	_, err := db.Table("posts").WhereEq("id", ctx.Row["id"]).Update(ctx, db.Values{"deleted_at": date.Now(ctx)})

	return nil, err
}

func bulkDeletePosts(ctx *admin.ActionCtx) (*admin.Effects, error) {
	records, err := ctx.Records()
	if err != nil {
		return nil, err
	}
	_, err = records.(*db.Query).Update(ctx, db.Values{"deleted_at": date.Now(ctx)})

	return nil, err
}
