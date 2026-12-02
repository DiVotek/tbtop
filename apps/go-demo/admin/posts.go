package admin

import (
	tbtop "github.com/DiVotek/tbtop/packages/go"
	"go.laravel.com/date"
	"go.laravel.com/db"
)

var softDeletes = tbtop.SQLSoftDeletes{Table: "posts"}

func postsPage() *tbtop.Page {
	return &tbtop.Page{
		Path:  "posts",
		Title: "Posts",
		Nav:   &tbtop.NavEntry{Label: "Posts", Icon: "file-text", Group: "Content", Order: 2},
		View: func(s *tbtop.S, _ *tbtop.PageCtx) (any, error) {
			return s.SoftDeletes(postsTable(s), softDeletes), nil
		},
	}
}

func postsTable(s *tbtop.S) *tbtop.TableBuilder {
	return s.Table("posts").Source(tbtop.TableSource{Table: "posts"}).Columns(
		tbtop.Col("title").Label("Title").Translatable().Sortable().Searchable(),
		tbtop.Col("author").Label("Author").Sortable().Searchable().
			Related(tbtop.RelatedColumn{Relation: "author", Table: "users", Column: "name", ForeignKey: "author_id"}),
		tbtop.Col("published").Label("Published").Toggle().OnSave(savePublished),
		tbtop.Col("views").Label("Views").Number().Sortable().
			Summarize(tbtop.SummarySum("Total"), tbtop.SummaryAvg("Average")),
		tbtop.Col("published_at").Label("Published at").Date("Y-m-d").Sortable(),
	).
		Searchable("slug").
		Filters(
			s.Select("published").Label("Status").Options([]tbtop.Choice{
				tbtop.Opt("1", "Published"), tbtop.Opt("0", "Draft"),
			}),
		).
		Tabs(
			tbtop.NewTab("published").Label("Published").Count().
				Query(func(_ *tbtop.Ctx, q any) (any, error) { return q.(*db.Query).WhereEq("published", true), nil }),
		).
		DefaultSort("published_at", "desc").
		Selects("id").
		RecordURL(func(row tbtop.Row) string { return "/admin/posts/" + tbtop.PHPString(row["id"]) + "/edit" }).
		HeaderActions(
			s.Action("createPost").Label("New post").Icon("plus").URL("/admin/posts/create"),
			s.ExportAction(tbtop.ExportOpts{Filename: "posts"}),
		).
		RowActions(s.DeleteAction(deletePost)).
		BulkActions(s.BulkDeleteAction(bulkDeletePosts)).
		Query(func(*tbtop.Ctx) (any, error) { return db.Table("posts"), nil })
}

func savePublished(ctx *tbtop.ActionCtx, row tbtop.Row, value any) (*tbtop.Effects, error) {
	_, err := db.Table("posts").WhereEq("id", row["id"]).Update(ctx, db.Values{"published": value == true})

	return nil, err
}

// Deletes are soft: the Trashed tab restores or force-deletes them.
func deletePost(ctx *tbtop.ActionCtx) (*tbtop.Effects, error) {
	_, err := db.Table("posts").WhereEq("id", ctx.Row["id"]).Update(ctx, db.Values{"deleted_at": date.Now(ctx)})

	return nil, err
}

func bulkDeletePosts(ctx *tbtop.ActionCtx) (*tbtop.Effects, error) {
	records, err := ctx.Records()
	if err != nil {
		return nil, err
	}
	_, err = records.(*db.Query).Update(ctx, db.Values{"deleted_at": date.Now(ctx)})

	return nil, err
}
