package admin_test

import (
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/admintest"
)

func storedFile(path string) map[string]any {
	return map[string]any{"path": path, "url": "http://example.com/storage/" + path}
}

// A stored upload ships with its URL wherever it sits: in a repeater row and in
// a modal's form too, not only at the form's top level. Without one the field
// shows the file's name beside an empty grey thumbnail.
func TestStoredUploadsShipWithTheirURLsInRowsAndModals(t *testing.T) {
	panel := &admin.Panel{Prefix: "/admin", AllowGuests: true, Pages: []*admin.Page{{
		Path: "brand", Title: "Brand",
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Stack(
				s.Form("brand",
					s.Upload("logo").Accept("image/*"),
					s.Repeater("slides").Fields(s.Text("title"), s.Upload("image")),
				).Record(map[string]any{
					"logo":   "uploads/logo.png",
					"slides": []any{map[string]any{"title": "One", "image": "uploads/one.png"}},
				}),
				s.Action("editLogo").Modal("Logo", s.Form("logoForm", s.Upload("logo"))).
					Query(func(*admin.ActionCtx) (map[string]any, error) {
						return map[string]any{"logo": "uploads/modal.png"}, nil
					}, admin.NeedRow),
			), nil
		},
	}}}
	page := admintest.New(t, install(t, panel).Client, "/admin").Page("brand")

	page.AssertFieldValue("logo", storedFile("uploads/logo.png")).
		AssertFieldValue("slides", []any{map[string]any{"title": "One", "image": storedFile("uploads/one.png")}})
	page.OpenAction("editLogo", admintest.Call{Row: admintest.Bag{"id": 1}}).
		AssertFormData(admintest.Bag{"logo": storedFile("uploads/modal.png")})
}
