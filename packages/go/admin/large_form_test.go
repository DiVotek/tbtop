package admin_test

import (
	"fmt"
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/admintest"
)

// lexicalArticle is a richtext value of n paragraphs, each with one bold word:
// about 33 JSON members a paragraph, as the editor sends it.
func lexicalArticle(n int) admintest.Bag {
	text := func(s string, format int) map[string]any {
		return map[string]any{"type": "text", "version": 1, "text": s, "format": format, "detail": 0, "mode": "normal", "style": ""}
	}
	paragraphs := make([]any, 0, n)
	for i := range n {
		paragraphs = append(paragraphs, map[string]any{
			"type": "paragraph", "version": 1, "direction": "ltr", "format": "", "indent": 0,
			"textFormat": 0, "textStyle": "",
			"children": []any{text(fmt.Sprintf("Paragraph %d with a ", i), 0), text("bold", 1), text(" word.", 0)},
		})
	}

	return admintest.Bag{"root": map[string]any{"type": "root", "version": 1, "direction": "ltr", "format": "", "indent": 0, "children": paragraphs}}
}

// A long article is far more than the framework's default 1000 input fields
// once its richtext tree is counted key by key; the panel's routes take it.
func TestALongRichtextArticleSaves(t *testing.T) {
	var saved map[string]any
	panel := &admin.Panel{Prefix: "/admin", AllowGuests: true, Pages: []*admin.Page{{
		Path: "post", Title: "Post",
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Form("post", s.Richtext("body")).OnSubmit(func(_ *admin.ActionCtx, in map[string]any) (admin.Outcome, error) {
				saved = in

				return admin.NewEffects().Notify("saved"), nil
			}), nil
		},
	}}}
	page := admintest.New(t, install(t, panel).Client, "/admin").Page("post")

	page.Form("post").Fill(admintest.Bag{"body": lexicalArticle(200)}).Submit().AssertHasNoErrors().AssertNotified("saved")
	if saved == nil {
		t.Fatal("the form handler never ran")
	}
}
