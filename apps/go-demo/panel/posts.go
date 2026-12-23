package panel

import (
	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/model"

	"app/models"
)

var softDeletes = admin.SQLSoftDeletes{Table: "posts"}

func postsPage() *admin.Page {
	return &admin.Page{
		Path:  "posts",
		Title: "Posts",
		Nav: &admin.NavEntry{Label: "Posts", Icon: "file-text", Group: "Content", Order: 1,
			BadgeFn: func(ctx *admin.Ctx) (string, error) {
				count, err := model.Query[models.Post]().WhereNull("deleted_at").Count(ctx)

				return admin.ToString(count), err
			}},
		View: func(s *admin.S, page *admin.PageCtx) (admin.Node, error) {
			return s.SoftDeletes(postsTable(s, viewer(page.Ctx)), softDeletes), nil
		},
	}
}

// viewer is the signed-in user; nil for a guest.
func viewer(ctx *admin.Ctx) *models.User {
	user, _ := ctx.User.(*models.User)

	return user
}

// postScope: admins see every post, other users only their own.
func postScope(user *models.User) func(q *model.Builder[models.Post]) *model.Builder[models.Post] {
	return func(q *model.Builder[models.Post]) *model.Builder[models.Post] {
		if user == nil || user.Role != "admin" {
			var id int64
			if user != nil {
				id = user.ID
			}

			return q.WhereEq("author_id", id)
		}

		return q
	}
}

// postsTable is scoped by postScope; the scope holds for every query of the
// table: rows, counts, tabs, export, actions.
func postsTable(s *admin.S, user *models.User) *admin.TableBuilder {
	return s.TableFor[models.Post]().
		Scope(postScope(user)).
		Columns(
			admin.Col("title").Label("Title").Translatable().Sortable().Searchable().
				DescriptionUsing(func(post models.Post) string { return "/" + post.Slug }),
			admin.Col("author.name").Label("Author").Sortable().Searchable().VisibleFrom("md"),
			admin.Col("published").Label("Published").Toggle().OnSave(savePublished).VisibleFrom("md"),
			admin.Col("views").Label("Views").Number().Sortable().VisibleFrom("md").
				Summarize(admin.SummarySum("Total"), admin.SummaryAvg("Average")),
			admin.Col("published_at").Label("Published at").Date("Y-m-d").Sortable().VisibleFrom("md"),
		).
		Searchable("slug").
		Filters(
			s.Select("published").Label("Status").Options(
				admin.Opt("1", "Published"), admin.Opt("0", "Draft"),
			),
		).
		Tabs(
			admin.NewTab("published").Label("Published").Count().
				Scope(func(q *model.Builder[models.Post]) *model.Builder[models.Post] { return q.WhereEq("published", true) }),
		).
		DefaultSort("published_at", "desc").
		RecordURL(func(post models.Post) string { return editURL(post.ID) }).
		HeaderActions(
			s.Action("createPost").Label("New post").Icon("plus").URL("/admin/posts/new"),
			s.ExportAction(admin.ExportOpts{Filename: "posts"}),
		).
		RowActions(
			s.ViewActionFor(admin.ViewFor[models.Post]{
				Title: "Post",
				Body: s.Stack(
					s.DisplayText("Slug").Variant("muted"), s.DisplayValue(nil).Field("slug"),
					s.DisplayText("Views").Variant("muted"), s.DisplayValue(nil).Field("views"),
				),
			}),
			s.RowAction("delete", deletePost).Label("Delete").Color("danger").
				Confirm("Delete this post?", "It moves to the Trashed tab."),
		).
		BulkActions(s.BulkAction("delete-selected", bulkDeletePosts).Label("Delete selected").Color("danger").
			Confirm("Delete the selected posts?", "They move to the Trashed tab."))
}

func savePublished(ctx *admin.ActionCtx, post models.Post, published bool) (*admin.Effects, error) {
	return nil, model.Update(ctx, &post, db.Values{"published": published})
}

// Deletes are soft: the Trashed tab restores or force-deletes them.
func deletePost(ctx *admin.ActionCtx, post models.Post) (*admin.Effects, error) {
	if err := model.Update(ctx, &post, db.Values{"deleted_at": date.Now(ctx)}); err != nil {
		return nil, err
	}

	return admin.NewEffects().Notify("Post deleted.").RefreshTable(), nil
}

func bulkDeletePosts(ctx *admin.ActionCtx, posts *model.Builder[models.Post]) (*admin.Effects, error) {
	_, err := posts.Update(ctx, db.Values{"deleted_at": date.Now(ctx)})

	return nil, err
}
