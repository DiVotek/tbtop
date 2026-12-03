package admin_test

import (
	"strings"
	"testing"

	"go.laravel.com/web"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/admintest"
)

// stringsPanel serves one page at labels/{lang}: the path picks the user's UI
// locale, so requests in two languages hit the same panel side by side.
func stringsPanel() *admin.Panel {
	return &admin.Panel{
		Prefix: "/admin", Locales: []string{"en", "uk"}, Locale: "en",
		User: func(r *web.Request) any {
			for _, part := range strings.Split(r.URL.Path, "/") {
				if part == "uk" || part == "en" || part == "de" {
					return part
				}
			}

			return nil
		},
		UserLocale:     func(user any) string { return user.(string) },
		OnLocaleChange: func(*web.Request, any, string) error { return nil },
		Abilities:      admin.Abilities{},
		Strings: map[string]map[string]string{
			"en": {"post.title": "Title", "post.help": "Shown in the menu", "post.main": "Main", "post.draft": "Draft", "post.status": "Status", "post.page": "Post"},
			"uk": {"post.title": "Заголовок", "post.help": "Видно в меню", "post.main": "Основне", "post.draft": "Чернетка", "post.status": "Статус", "post.page": "Допис"},
		},
		Pages: []*admin.Page{{
			Path: "labels/{lang}", Title: "post.page",
			View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
				form := s.Form("post",
					s.Section(
						s.Text("title").Label("post.title").HelperText("post.help").Required(),
						s.Select("status").Label("post.status").Options(admin.Opt("draft", "post.draft"), admin.Opt("live", "Live")),
						s.Text("note").Label("A plain label"),
					).Title("post.main"),
				).Record(map[string]any{"title": "post.title", "note": "post.help"}).OnSubmit(func(*admin.ActionCtx, map[string]any) (admin.Outcome, error) { return nil, nil })

				return form, nil
			},
		}},
	}
}

// node finds the first node of kind (and name) in a wire tree.
func node(tree any, kind, name string) map[string]any {
	switch v := tree.(type) {
	case map[string]any:
		if v["kind"] == kind && (name == "" || v["name"] == name) {
			return v
		}
		for _, child := range v {
			if found := node(child, kind, name); found != nil {
				return found
			}
		}
	case []any:
		for _, child := range v {
			if found := node(child, kind, name); found != nil {
				return found
			}
		}
	}

	return nil
}

func options(n map[string]any) map[string]any { o, _ := n["options"].(map[string]any); return o }

func TestHostStringsShowInTheRequestsLanguage(t *testing.T) {
	client := install(t, stringsPanel())
	for _, tc := range []struct{ lang, page, title, help, main, draft string }{
		{"uk", "Допис", "Заголовок", "Видно в меню", "Основне", "Чернетка"},
		{"en", "Post", "Title", "Shown in the menu", "Main", "Draft"},
		// a UI locale without a dictionary falls back to Panel.Locale's
		{"de", "Post", "Title", "Shown in the menu", "Main", "Draft"},
	} {
		t.Run(tc.lang, func(t *testing.T) {
			t.Parallel()
			for range 20 {
				page := admintest.New(t, client.Client, "/admin").Page("labels/{lang}", admintest.Params{"lang": tc.lang}).AssertOK().AssertTitle(tc.page)
				tree := page.Response().JSON
				title := options(node(tree, "text", "title"))
				if title["label"] != tc.title || title["helperText"] != tc.help {
					t.Fatalf("%s: title field label %v, helper %v", tc.lang, title["label"], title["helperText"])
				}
				if got := options(node(tree, "section", ""))["title"]; got != tc.main {
					t.Fatalf("%s: section title %v", tc.lang, got)
				}
				opts, _ := options(node(tree, "select", "status"))["options"].([]any)
				if first, _ := opts[0].(map[string]any); first["label"] != tc.draft {
					t.Fatalf("%s: option label %v", tc.lang, first["label"])
				}
				if second, _ := opts[1].(map[string]any); second["label"] != "Live" {
					t.Fatalf("%s: a plain option label changed to %v", tc.lang, second["label"])
				}
				if got := options(node(tree, "text", "note"))["label"]; got != "A plain label" {
					t.Fatalf("%s: a plain label changed to %v", tc.lang, got)
				}
				page.AssertFieldValue("title", "post.title").AssertFieldValue("note", "post.help")
			}
		})
	}
}

// A validation error names the field by its translated label. The errors
// travel through the session, which the test client shares, so one at a time.
func TestAValidationErrorNamesTheFieldInTheRequestsLanguage(t *testing.T) {
	client := install(t, stringsPanel())
	for lang, want := range map[string]string{"uk": "Заголовок", "en": "Title"} {
		page := admintest.New(t, client.Client, "/admin").Page("labels/{lang}", admintest.Params{"lang": lang})
		errs := page.Form("post").Fill(admintest.Bag{"title": ""}).Submit().Errors()
		if len(errs["title"]) == 0 || !strings.Contains(errs["title"][0], want) {
			t.Fatalf("%s: the error is %v, want it to name %q", lang, errs["title"], want)
		}
	}
}
