package admin

import (
	"encoding/json"
	"time"

	tbtop "github.com/DiVotek/tbtop/packages/go"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/model"

	"app/models"
)

func postCreatePage() *tbtop.Page {
	return &tbtop.Page{
		Path:  "posts/create",
		Title: "New post",
		Breadcrumbs: func(*tbtop.PageCtx) []tbtop.Crumb {
			return []tbtop.Crumb{{Label: "Posts", URL: "/admin/posts"}, {Label: "New"}}
		},
		View: func(s *tbtop.S, _ *tbtop.PageCtx) (any, error) {
			return postForm(s, nil).OnSubmit(func(ctx *tbtop.ActionCtx) (tbtop.Outcome, error) {
				values := postValues(ctx)
				values["created_at"], values["updated_at"] = date.Now(ctx), date.Now(ctx)
				id, err := db.Table("posts").InsertGetID(ctx, values)
				if err != nil {
					return nil, err
				}

				return tbtop.NewEffects().Notify("Post created.").Redirect(editURL(id)), nil
			}), nil
		},
	}
}

func postEditPage() *tbtop.Page {
	return &tbtop.Page{
		Path:  "posts/{post}/edit",
		Title: "Edit post",
		View: func(s *tbtop.S, page *tbtop.PageCtx) (any, error) {
			post, err := model.Find[models.Post](page, page.Params["post"])
			if err != nil {
				return nil, err
			}
			record, err := asRecord(post)
			if err != nil {
				return nil, err
			}

			return postForm(s, post.ID).Record(record).OnSubmit(func(ctx *tbtop.ActionCtx) (tbtop.Outcome, error) {
				values := postValues(ctx)
				values["updated_at"] = date.Now(ctx)
				if _, err := db.Table("posts").WhereEq("id", post.ID).Update(ctx, values); err != nil {
					return nil, err
				}

				return tbtop.NewEffects().Notify("Post saved."), nil
			}), nil
		},
	}
}

// postForm is the shared post form; id ignores the record's own slug in unique.
func postForm(s *tbtop.S, id any) *tbtop.FormBuilder {
	slug := s.Text("slug").Label("Slug").Required().Rules("max:200", "regex:/^[a-z0-9-]+$/").Unique("posts", "slug")
	if id != nil {
		slug = slug.Ignore(id)
	}

	return s.Form("post",
		s.Section(
			s.Text("title").Label("Title").Translatable().Required().Rules("max:200"),
			slug,
			s.Textarea("intro").Label("Intro").Translatable(),
		).Title("Content"),
		s.Section(
			s.Boolean("published").Label("Published"),
			s.Datetime("published_at").Label("Published at").HiddenIf(tbtop.If("published", "=", false)),
			s.Number("views").Label("Views").Rules("integer", "min:0"),
			s.Relation("author_id").Label("Author").LabelKey("name").Searchable().
				Query(func(*tbtop.Ctx, map[string]string) (any, error) { return db.Table("users"), nil }),
			s.Colorpicker("color").Label("Color"),
		).Title("Publishing").Columns(tbtop.Cols(2)),
		s.Repeater("sections").Label("Sections").Collapsible().Summary("heading").
			Set("fields", []any{s.Text("heading").Label("Heading").Required(), s.Textarea("body").Label("Body")}),
		s.ActionsRow(
			s.Action("save").Label("Save").Color("primary").Keybinding("mod+s").Submit(),
			s.Action("cancel").Label("Cancel").URL("/admin/posts"),
		),
	)
}

// postValues maps the validated form to columns; JSON columns are encoded.
func postValues(ctx *tbtop.ActionCtx) db.Values {
	f := ctx.Form

	return db.Values{
		"title":        db.NewJSON(f["title"]),
		"intro":        nullableJSON(f["intro"]),
		"slug":         f["slug"],
		"published":    f["published"] == true,
		"published_at": parseTime(f["published_at"]),
		"views":        orZero(f["views"]),
		"author_id":    f["author_id"],
		"color":        f["color"],
		"sections":     nullableJSON(f["sections"]),
	}
}

func nullableJSON(v any) any {
	if v == nil {
		return nil
	}

	return db.NewJSON(v)
}

func parseTime(v any) any {
	text, ok := v.(string)
	if !ok || text == "" {
		return nil
	}
	parsed, err := time.Parse(time.DateTime, text)
	if err != nil {
		return nil
	}

	return parsed
}

func orZero(v any) any {
	if v == nil {
		return 0
	}

	return v
}

func editURL(id any) string { return "/admin/posts/" + tbtop.PHPString(id) + "/edit" }

// asRecord is a model as the form's record: its JSON shape.
func asRecord(v any) (map[string]any, error) {
	raw, err := json.Marshal(v)
	if err != nil {
		return nil, err
	}
	out := map[string]any{}

	return out, json.Unmarshal(raw, &out)
}
