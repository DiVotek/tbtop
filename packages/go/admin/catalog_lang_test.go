package admin_test

import (
	"encoding/json"
	"os"
	"regexp"
	"slices"
	"strings"
	"testing"
	"testing/fstest"

	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/inertia"
	"go.laravel.com/laraveltest"
	"go.laravel.com/web"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/admintest"
)

// catalogLang is a host's lang files overriding the panel's own keys: one in
// Ukrainian, and German, a language the package ships no catalog for.
var catalogLang = fstest.MapFS{
	"uk.json": {Data: []byte(`{"action.save": "Записати"}`)},
	"de.json": {Data: []byte(`{"action.save": "Speichern"}`)},
}

// catalogPanel picks the UI locale from the path and renders the package's
// "action.save" and "action.delete" server-side.
func catalogPanel(messages map[string]map[string]string) *admin.Panel {
	return &admin.Panel{
		Prefix: "/admin", Locales: []string{"uk", "en", "de"}, Locale: "en",
		Messages: messages,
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
		Pages: []*admin.Page{{
			Path: "words/{lang}", Title: "Words",
			View: func(s *admin.S, ctx *admin.PageCtx) (admin.Node, error) {
				return s.DisplayText("[" + ctx.Trans("action.save") + "|" + ctx.Trans("action.delete") + "]"), nil
			},
		}},
	}
}

func installCatalog(t *testing.T, panel *admin.Panel, files fstest.MapFS) *admintest.Panel {
	t.Helper()
	options := laravel.Options{
		Packages:   []laravel.Package{admin.New(panel)},
		Middleware: func(m *laravel.Middleware, _ *config.Config) { m.Web.Append(inertia.Middleware{}) },
	}
	if files != nil {
		options.Translations = files
	}
	client := laraveltest.New(t, options, laraveltest.Env(map[string]string{"SESSION_DRIVER": "memory", "INERTIA_SSR": "false"}))

	return admintest.New(t, client.Client, "/admin")
}

func sharedMessages(page *admintest.Page) map[string]any {
	body, _ := page.Response().JSON.(map[string]any)
	props, _ := body["props"].(map[string]any)
	tbtop, _ := props["tbtop"].(map[string]any)
	messages, _ := tbtop["messages"].(map[string]any)

	return messages
}

// The package's catalog is registered with the framework: a key in the host's
// lang/<locale>.json overrides it on the server and in the client's messages,
// a new lang file adds a language, and a key the host leaves alone keeps the
// package's text (English for a language the package doesn't ship).
func TestTheHostsLangFilesOverrideThePackageCatalog(t *testing.T) {
	panel := installCatalog(t, catalogPanel(nil), catalogLang)
	for _, tc := range []struct{ lang, save, del string }{
		{"uk", "Записати", "Видалити"},
		{"de", "Speichern", "Delete"},
		{"en", "Save", "Delete"},
	} {
		page := panel.Page("words/{lang}", admintest.Params{"lang": tc.lang}).AssertOK()
		if want := "[" + tc.save + "|" + tc.del + "]"; !strings.Contains(page.Response().Body, want) {
			t.Fatalf("%s: the page does not show %q", tc.lang, want)
		}
		messages := sharedMessages(page)
		if messages["action.save"] != tc.save || messages["action.delete"] != tc.del {
			t.Fatalf("%s: client messages save=%v delete=%v, want %q, %q", tc.lang, messages["action.save"], messages["action.delete"], tc.save, tc.del)
		}
	}
}

// Without host lang files the package's own catalog is what both sides read.
func TestThePackageCatalogWithoutHostLangFiles(t *testing.T) {
	page := installCatalog(t, catalogPanel(nil), nil).Page("words/{lang}", admintest.Params{"lang": "uk"}).AssertOK()
	if !strings.Contains(page.Response().Body, "[Зберегти|Видалити]") {
		t.Fatal("the page does not show the package's Ukrainian catalog")
	}
	if got := sharedMessages(page)["action.save"]; got != "Зберегти" {
		t.Fatalf("client action.save = %v, want Зберегти", got)
	}
}

// Panel.Messages still win over the host's lang files.
func TestPanelMessagesWinOverTheHostsLangFiles(t *testing.T) {
	panel := catalogPanel(map[string]map[string]string{"uk": {"action.save": "Зберегти зміни"}})
	page := installCatalog(t, panel, catalogLang).Page("words/{lang}", admintest.Params{"lang": "uk"}).AssertOK()
	if !strings.Contains(page.Response().Body, "[Зберегти зміни|Видалити]") {
		t.Fatal("Panel.Messages did not win on the server")
	}
	if got := sharedMessages(page)["action.save"]; got != "Зберегти зміни" {
		t.Fatalf("client action.save = %v, want Зберегти зміни", got)
	}
}

// The package ships Ukrainian for Laravel's validation templates: a panel in
// Ukrainian shows its errors in Ukrainian with no lang file of the host's.
func TestThePackageTranslatesValidationMessages(t *testing.T) {
	client := laraveltest.New(t, laravel.Options{
		Packages:   []laravel.Package{admin.New(langPanel())},
		Middleware: func(m *laravel.Middleware, _ *config.Config) { m.Web.Append(inertia.Middleware{}) },
	}, laraveltest.Env(map[string]string{"SESSION_DRIVER": "memory", "INERTIA_SSR": "false"}))
	for lang, want := range map[string]string{"uk": "Поле Title обов’язкове.", "en": "The Title field is required."} {
		page := admintest.New(t, client.Client, "/admin").Page("posts/{lang}", admintest.Params{"lang": lang})
		errs := page.Form("post").Fill(admintest.Bag{"title": ""}).Submit().Errors()
		if len(errs["title"]) == 0 || errs["title"][0] != want {
			t.Fatalf("%s: the error is %v, want %q", lang, errs["title"], want)
		}
	}
}

// Every translation of a Laravel message keeps the English text's
// placeholders, or a value would go missing from the message.
func TestTheLaravelMessagesKeepTheirPlaceholders(t *testing.T) {
	raw, err := os.ReadFile("lang/laravel/uk.json")
	if err != nil {
		t.Fatal(err)
	}
	var lines map[string]any
	if err := json.Unmarshal(raw, &lines); err != nil {
		t.Fatal(err)
	}
	placeholder := regexp.MustCompile(`:[a-z]+`)
	set := func(text string) string {
		found := placeholder.FindAllString(text, -1)
		slices.Sort(found)

		return strings.Join(slices.Compact(found), " ")
	}
	for english, value := range lines {
		forms, plural := value.(map[string]any)
		if !plural {
			forms = map[string]any{"other": value}
		}
		for form, text := range forms {
			if got, want := set(text.(string)), set(english); got != want {
				t.Errorf("%q (%s): placeholders %q, want %q", english, form, got, want)
			}
		}
	}
}
