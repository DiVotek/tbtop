package admin_test

import (
	"strings"
	"testing"
	"testing/fstest"

	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/inertia"
	"go.laravel.com/lang"
	"go.laravel.com/laraveltest"
	"go.laravel.com/web"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/admintest"
)

// hostLang is a host's lang/uk.json, as laravel lang:publish uk and the host
// fill it: its own labels and Laravel's validation templates, keyed by English.
var hostLang = fstest.MapFS{"uk.json": {Data: []byte(`{
	"Title": "Заголовок",
	"Draft": "Чернетка",
	"Post": "Допис",
	"The :attribute field is required.": "Поле :attribute обов’язкове.",
	"Rendered in :lang": "Показано мовою :lang"
}`)}}

// langPanel picks the user's UI locale from the path, like stringsPanel, and
// keeps no dictionary of its own: every text reads from the host's lang files.
func langPanel() *admin.Panel {
	return &admin.Panel{
		Prefix: "/admin", Locales: []string{"uk", "en"}, Locale: "en",
		User: func(r *web.Request) any {
			for _, part := range strings.Split(r.URL.Path, "/") {
				if part == "uk" || part == "en" {
					return part
				}
			}

			return nil
		},
		UserLocale:     func(user any) string { return user.(string) },
		OnLocaleChange: func(*web.Request, any, string) error { return nil },
		Abilities:      admin.Abilities{},
		Pages: []*admin.Page{{
			Path: "posts/{lang}", Title: "Post",
			View: func(s *admin.S, ctx *admin.PageCtx) (admin.Node, error) {
				return s.Form("post",
					// lang.Get in a page reads the panel's UI locale, not APP_LOCALE
					s.DisplayText(lang.Get(ctx, "Rendered in :lang", "lang", ctx.Locale)),
					s.Text("title").Label("Title").Required(),
					s.Select("status").Options(admin.Opt("draft", "Draft"), admin.Opt("live", "Live")),
				).OnSubmit(func(*admin.ActionCtx, map[string]any) (admin.Outcome, error) { return nil, nil }), nil
			},
		}},
	}
}

func installWithLang(t *testing.T, panel *admin.Panel) *laraveltest.Client {
	t.Helper()

	return laraveltest.New(t, laravel.Options{
		Packages:     []laravel.Package{admin.New(panel)},
		Translations: hostLang,
		Middleware:   func(m *laravel.Middleware, _ *config.Config) { m.Web.Append(inertia.Middleware{}) },
	}, laraveltest.Env(map[string]string{"SESSION_DRIVER": "memory", "INERTIA_SSR": "false"}))
}

// Host text written in English reads from the host's lang/*.json in the
// panel's UI locale; text without a translation stays as written.
func TestHostTextReadsTheHostsLangFiles(t *testing.T) {
	client := installWithLang(t, langPanel())
	for _, tc := range []struct{ lang, page, title, draft, shown string }{
		{"uk", "Допис", "Заголовок", "Чернетка", "Показано мовою uk"},
		{"en", "Post", "Title", "Draft", "Rendered in en"},
	} {
		page := admintest.New(t, client.Client, "/admin").Page("posts/{lang}", admintest.Params{"lang": tc.lang}).AssertOK().AssertTitle(tc.page)
		tree := page.Response().JSON
		if got := options(node(tree, "text", "title"))["label"]; got != tc.title {
			t.Fatalf("%s: title label %v, want %q", tc.lang, got, tc.title)
		}
		opts, _ := options(node(tree, "select", "status"))["options"].([]any)
		if first, _ := opts[0].(map[string]any); first["label"] != tc.draft {
			t.Fatalf("%s: option label %v, want %q", tc.lang, first["label"], tc.draft)
		}
		if second, _ := opts[1].(map[string]any); second["label"] != "Live" {
			t.Fatalf("%s: an untranslated label changed to %v", tc.lang, second["label"])
		}
		if body := page.Response().Body; !strings.Contains(body, tc.shown) {
			t.Fatalf("%s: lang.Get in the page did not use the panel locale, want %q", tc.lang, tc.shown)
		}
	}
}

// Laravel's validation templates are translated by the host's lang files, the
// field named by its translated label.
func TestValidationMessagesReadTheHostsLangFiles(t *testing.T) {
	client := installWithLang(t, langPanel())
	for lang, want := range map[string]string{"uk": "Поле Заголовок обов’язкове.", "en": "The Title field is required."} {
		page := admintest.New(t, client.Client, "/admin").Page("posts/{lang}", admintest.Params{"lang": lang})
		errs := page.Form("post").Fill(admintest.Bag{"title": ""}).Submit().Errors()
		if len(errs["title"]) == 0 || errs["title"][0] != want {
			t.Fatalf("%s: the error is %v, want %q", lang, errs["title"], want)
		}
	}
}

// Outside a Laravel application Text keeps the text as written.
func TestTextOutsideAnApplicationIsTheTextAsWritten(t *testing.T) {
	ctx := admin.NewCtx(nil)
	ctx.Locale = "uk"
	if got := ctx.Text("Title"); got != "Title" {
		t.Fatalf("Text = %q, want the text as written", got)
	}
}
