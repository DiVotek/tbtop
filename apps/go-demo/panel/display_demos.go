package panel

import (
	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/model"

	"app/models"
)

// recordDetailPage is a read-only detail view composed from display primitives.
func recordDetailPage() *admin.Page {
	return &admin.Page{
		Path:  "record-detail",
		Title: "Record detail",
		Nav:   &admin.NavEntry{Group: "Content", Label: "Record detail", Order: 9, Icon: "file-text"},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Stack(
				s.DisplayText("Order #1042").Variant("heading"),
				s.DisplayText("A read-only detail view composed from display primitives.").Variant("muted"),
				s.Section(
					s.DisplayValue("paid").Badge(admin.Badges{"paid": {Color: "success"}, "pending": {Color: "warning"}}),
					s.DisplayValue(true).Boolean(admin.BooleanStyle{TrueColor: "success", FalseColor: "gray"}),
					s.DisplayValue("shipped").Icon(admin.IconMap{
						"shipped": {Icon: "truck", Color: "success"}, "packing": {Icon: "package", Color: "warning"},
					}),
					s.DisplayValue(4999).Money("USD"),
					s.DisplayValue("2024-03-15 10:30:00").Date("Y-m-d"),
					s.DisplayValue("TT-1042-9KX7").Copyable("Tracking number copied!"),
				).Title("Summary"),
				s.Section(
					s.DisplayImage("/logo.svg").Alt("Product cover").Caption("Primary product image"),
				).Title("Cover"),
				s.Section(s.DisplayRichtext(notesState())).Title("Notes"),
				s.Section(s.DisplayKeyValue(
					admin.KV("SKU", "TT-1042"), admin.KV("Weight", "1.2 kg"), admin.KV("Color", "Walnut"),
				)).Title("Attributes"),
			), nil
		},
	}
}

// notesState is a stored Lexical editor state.
func notesState() map[string]any {
	text := map[string]any{"detail": 0, "format": 0, "mode": "normal", "style": "", "text": "Handle with care — fragile finish.", "type": "text", "version": 1}
	paragraph := map[string]any{"children": []any{text}, "direction": "ltr", "format": "", "indent": 0, "type": "paragraph", "version": 1}

	return map[string]any{"root": map[string]any{
		"children": []any{paragraph}, "direction": "ltr", "format": "", "indent": 0, "type": "root", "version": 1,
	}}
}

// postDocumentsPage is a private-disk upload under a record route.
func postDocumentsPage() *admin.Page {
	return &admin.Page{
		Path:  "posts/{post}/documents",
		Title: "Post documents",
		View: func(s *admin.S, page *admin.PageCtx) (admin.Node, error) {
			post, err := model.Find[models.Post](page, page.Params["post"])
			if err != nil {
				return nil, err
			}

			return s.Stack(
				s.DisplayText("Documents for: "+post.Title.V["en"]).Variant("heading"),
				s.Form("documents",
					// Private disk + list-form accept: PDFs and any image.
					s.Upload("contract").Label("Contract (private)").
						Disk("local").Directory("post-docs").Visibility("private").
						Accept("application/pdf", "image/*").MaxSize(10*1024*1024),
					s.ActionsRow(s.SaveAction()),
				).OnSubmit(func(ctx *admin.ActionCtx, _ map[string]any) (admin.Outcome, error) {
					return admin.Redirect(ctx.URL("posts.documents", ctx.Params["post"])), nil
				}),
			), nil
		},
	}
}

// centerLayoutPage renders in the center shell the sign-in screens use.
func centerLayoutPage() *admin.Page {
	return &admin.Page{
		Path:   "layout-preview/center",
		Title:  "Center layout preview",
		Layout: "center",
		Nav:    &admin.NavEntry{Group: "System", Section: "demos", Label: "Center layout preview", Order: 99, Icon: "eye"},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Stack(
				s.DisplayText("Center Layout").Variant("heading"),
				s.DisplayText("This page uses layout: center — no sidebar, header, or footer. "+
					"The sign-in screen uses this shell.").Variant("muted"),
				s.DisplayAlert("You are seeing the center layout.").Title("Center layout active").Color(admin.ColorInfo),
				s.FormFor[signInDemo]("demo",
					s.Text("email").Label("Email").Required(),
					s.Password("password").Label("Password").Required(),
					s.ActionsRow(s.Action("submit").Label("Submit demo form").Color(admin.ColorPrimary).Submit()),
				).Record(signInDemo{}).OnSubmit(func(_ *admin.ActionCtx, in signInDemo) (admin.Outcome, error) {
					return admin.NewEffects().Notify("Form submitted: " + in.Email), nil
				}),
			), nil
		},
	}
}

type signInDemo struct {
	Email    string `json:"email"`
	Password string `json:"password"`
}
