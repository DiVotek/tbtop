package panel

import (
	"reflect"
	"time"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/model"

	"app/models"
)

// PostInput is what the post form submits.
type PostInput struct {
	Title        models.Translations `json:"title"`
	Slug         string              `json:"slug"`
	Intro        models.Translations `json:"intro"`
	Published    bool                `json:"published"`
	PublishedAt  *time.Time          `json:"published_at"`
	Views        int64               `json:"views"`
	AuthorID     *int64              `json:"author_id"`
	Color        *string             `json:"color"`
	CoverMediaID *int64              `json:"cover_media_id"`
	Sections     []models.Section    `json:"sections"`
}

// values are the input as columns; JSON columns are encoded.
func (in PostInput) values() db.Values {
	return db.Values{
		"title": db.NewJSON(in.Title), "intro": nullableJSON(in.Intro), "slug": in.Slug,
		"published": in.Published, "published_at": in.PublishedAt, "views": in.Views,
		"author_id": in.AuthorID, "color": in.Color, "cover_media_id": in.CoverMediaID, "sections": nullableJSON(in.Sections),
	}
}

func postCreatePage() *admin.Page {
	return &admin.Page{
		Path:  "posts/new",
		Title: "New post",
		Breadcrumbs: func(*admin.PageCtx) []admin.Crumb {
			return []admin.Crumb{{Label: "Posts", URL: "/admin/posts"}, {Label: "New"}}
		},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return postForm(s, nil).OnSubmit(func(ctx *admin.ActionCtx, in PostInput) (admin.Outcome, error) {
				values := in.values()
				values["created_at"], values["updated_at"] = date.Now(ctx), date.Now(ctx)
				id, err := db.Table("posts").InsertGetID(ctx, values)
				if err != nil {
					return nil, err
				}

				return admin.NewEffects().Notify("Post created.").Redirect(editURL(id)), nil
			}), nil
		},
	}
}

func postEditPage() *admin.Page {
	return &admin.Page{
		Path:  "posts/{post}/edit",
		Title: "Edit post",
		View: func(s *admin.S, page *admin.PageCtx) (admin.Node, error) {
			post, err := model.Query[models.Post]().Scope(postScope(viewer(page.Ctx))).Find(page, page.Params["post"])
			if err != nil {
				return nil, err
			}

			form := postForm(s, post.ID).Record(post).OnSubmit(func(ctx *admin.ActionCtx, in PostInput) (admin.Outcome, error) {
				if err := model.Update(ctx, &post, in.values()); err != nil {
					return nil, err
				}

				return admin.NewEffects().Notify("Post saved."), nil
			})
			if post.DeletedAt == nil {
				return form, nil
			}

			// A trashed post: restore or delete it for good from its own page. The
			// actions act on the post loaded above, inside the same scope as the table.
			return s.Stack(s.ActionsRow(
				s.RestoreRecordAction(softDeletes, post.ID, func() *admin.Effects {
					return admin.NewEffects().Notify("Post restored.").Redirect(editURL(post.ID))
				}),
				s.ForceDeleteRecordAction(softDeletes, post.ID, func() *admin.Effects {
					return admin.NewEffects().Notify("Post deleted permanently.").Redirect("/admin/posts")
				}),
			), form), nil
		},
	}
}

// postForm is the shared post form; id ignores the record's own slug in unique.
func postForm(s *admin.S, id any) *admin.FormBuilder {
	slug := s.Text("slug").Label("Slug").Required().Rules("max:200", "regex:/^[a-z0-9-]+$/").Unique("posts", "slug")
	if id != nil {
		slug = slug.Ignore(id)
	}

	return s.FormFor[PostInput]("post",
		s.Section(
			s.Text("title").Label("Title").Translatable().Required().Rules("max:200"),
			slug,
			s.Textarea("intro").Label("Intro").Translatable(),
		).Title("Content"),
		s.Section(
			s.Boolean("published").Label("Published"),
			s.Datetime("published_at").Label("Published at").HiddenIf(admin.If("published", "=", false)),
			s.Number("views").Label("Views").Rules("integer", "min:0"),
			s.Relation("author_id").Label("Author").Searchable().From(model.Query[models.User](), "name"),
			s.Colorpicker("color").Label("Color"),
			s.Media("cover_media_id").Label("Cover image").Accept("image/*").Rules("nullable", "integer"),
		).Title("Publishing").Columns(admin.Cols(2)),
		s.Repeater("sections").Label("Sections").Collapsible().Summary("heading").
			Set("fields", []any{s.Text("heading").Label("Heading").Required(), s.Textarea("body").Label("Body")}),
		s.ActionsRow(
			s.Action("save").Label("Save").Color("primary").Keybinding("mod+s").Submit(),
			s.Action("cancel").Label("Cancel").URL("/admin/posts"),
		),
	)
}

// nullableJSON encodes a value for a nullable JSON column: nil stays NULL.
func nullableJSON[V any](v V) any {
	if reflect.ValueOf(v).IsNil() {
		return nil
	}

	return db.NewJSON(v)
}

func editURL(id any) string { return "/admin/posts/" + admin.ToString(id) + "/edit" }
