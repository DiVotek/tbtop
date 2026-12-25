package admin_test

import (
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/admintest"
)

// The page hands a stored upload to the client as {path, url}, and the client
// posts back only the path. admintest submits the prefilled record the same
// way, so a form saved again with its logo untouched passes validation.
func TestAdmintestResubmitsAStoredUploadAsItsPath(t *testing.T) {
	var saved map[string]any
	panel := &admin.Panel{Prefix: "/admin", AllowGuests: true, Pages: []*admin.Page{{
		Path: "settings", Title: "Settings",
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Form("settings",
				s.Text("name"),
				s.Upload("logo").Accept("image/*"),
				s.Upload("gallery").Multiple(),
				s.Section(s.Upload("icon")).Title("Brand"),
			).Record(map[string]any{
				"name": "Shop", "logo": "logos/a.png", "gallery": []any{"g/1.png", "g/2.png"}, "icon": "icons/i.png",
			}).OnSubmit(func(_ *admin.ActionCtx, in map[string]any) (admin.Outcome, error) {
				saved = in

				return admin.NewEffects().Notify("saved"), nil
			}), nil
		},
	}}}
	page := admintest.New(t, install(t, panel).Client, "/admin").Page("settings")

	page.Form("settings").Fill(admintest.Bag{"name": "Shop 2"}).Submit().AssertHasNoErrors().AssertNotified("saved")
	if saved["logo"] != "logos/a.png" || saved["icon"] != "icons/i.png" {
		t.Fatalf("stored uploads must come back as their paths, got %#v", saved)
	}
	gallery, _ := saved["gallery"].([]any)
	if len(gallery) != 2 || gallery[0] != "g/1.png" {
		t.Fatalf("a multiple upload must come back as its paths, got %#v", saved["gallery"])
	}
}
