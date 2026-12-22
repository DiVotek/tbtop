package admin_test

import (
	"go/parser"
	"go/token"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin"
	laravel "go.laravel.com"
	"go.laravel.com/db"
	"go.laravel.com/db/sqlite"
	"go.laravel.com/laraveltest"
)

// resourceApp is an app at a temp root with a panel package and a users
// model, on a SQLite database holding users and articles.
func resourceApp(t *testing.T) (*laraveltest.Client, string) {
	t.Helper()
	root := t.TempDir()
	files := map[string]string{
		"go.mod":         "module example.com/shop\n\ngo 1.27\n",
		"models/user.go": "package models\n\ntype User struct {\n\tID   int64  `json:\"id\"`\n\tName string `json:\"name\"`\n}\n",
		"panel/panel.go": "package panel\n\nimport \"github.com/DiVotek/tbtop/packages/go/admin\"\n\n" +
			"func Admin() *admin.Panel {\n\treturn &admin.Panel{\n\t\tID: \"admin\",\n\t\tPages: []*admin.Page{\n\t\t\tdashboardPage(),\n\t\t},\n\t}\n}\n",
	}
	for name, src := range files {
		path := filepath.Join(root, name)
		if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, []byte(src), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	panel := &admin.Panel{Prefix: "/admin", AllowGuests: true}
	client := laraveltest.New(t, laravel.Options{
		Drivers:  []db.Driver{sqlite.Driver},
		Packages: []laravel.Package{admin.New(panel)},
	}, laraveltest.Env(map[string]string{
		"APP_BASE_PATH": root,
		"DATABASE_URL":  "sqlite://" + filepath.Join(t.TempDir(), "app.sqlite"),
	}))
	for _, ddl := range []string{
		`create table users (id integer primary key autoincrement not null, name varchar not null)`,
		`create table articles (id integer primary key autoincrement not null, title varchar(120) not null,
			slug varchar not null, body text null, published tinyint(1) not null default '0',
			author_id integer null references users (id), created_at datetime null, updated_at datetime null)`,
		`create unique index articles_slug_unique on articles (slug)`,
	} {
		if _, err := db.Exec(client.Context(), ddl); err != nil {
			t.Fatal(err)
		}
	}

	return client, root
}

func readGo(t *testing.T, path string) string {
	t.Helper()
	src, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := parser.ParseFile(token.NewFileSet(), path, src, 0); err != nil {
		t.Fatalf("%s does not parse: %v\n%s", path, err, src)
	}

	return string(src)
}

func TestMakeResourceWritesPagesModelAndListsThem(t *testing.T) {
	client, root := resourceApp(t)
	client.CommandArgs([]string{"make:tbtop-resource", "Article", "--group", "Content"}).
		AssertSuccessful().AssertErrorOutputContains("panel/articles.go")

	pages := readGo(t, filepath.Join(root, "panel", "articles.go"))
	for _, want := range []string{
		`"example.com/shop/models"`,
		`s.Text("title").Label("Title").Required().Rules("max:120")`,
		`"unique:articles,slug"+ignore`,
		`s.Relation("author_id").Searchable().From(model.Query[models.User](), "name")`,
		`admin.Col("author.name")`,
		`Group: "Content"`,
	} {
		if !strings.Contains(pages, want) {
			t.Errorf("articles.go lacks %s", want)
		}
	}
	model := readGo(t, filepath.Join(root, "models", "article.go"))
	if !strings.Contains(model, `model:"belongs_to,foreign_key=author_id"`) || !strings.Contains(model, "Published bool") {
		t.Errorf("article.go:\n%s", model)
	}
	panel := readGo(t, filepath.Join(root, "panel", "panel.go"))
	if !strings.Contains(panel, "dashboardPage(),\n\t\t\tarticlesPage(),\n\t\t\tarticleCreatePage(),\n\t\t\tarticleEditPage(),") {
		t.Errorf("panel.go:\n%s", panel)
	}

	client.CommandArgs([]string{"make:tbtop-resource", "Article"}).AssertFailed().AssertErrorOutputContains("--force")
	client.CommandArgs([]string{"make:tbtop-resource", "Article", "--force"}).AssertSuccessful()
	if strings.Count(readGo(t, filepath.Join(root, "panel", "panel.go")), "articlesPage()") != 1 {
		t.Error("--force listed the pages twice")
	}
}

func TestMakeResourceFallsBackToTheModel(t *testing.T) {
	client, root := resourceApp(t)
	src := "package models\n\nimport \"time\"\n\ntype Tag struct {\n\tID int64 `json:\"id\"`\n\tLabel string `json:\"label\"`\n" +
		"\tPinnedAt *time.Time `json:\"pinned_at\"`\n}\n\nfunc (Tag) TableName() string { return \"labels\" }\n"
	if err := os.WriteFile(filepath.Join(root, "models", "tag.go"), []byte(src), 0o644); err != nil {
		t.Fatal(err)
	}
	client.CommandArgs([]string{"make:tbtop-resource", "Tag"}).AssertSuccessful().AssertErrorOutputContains("No table labels")
	pages := readGo(t, filepath.Join(root, "panel", "tags.go"))
	for _, want := range []string{`s.Text("label").Label("Label").Required()`, `s.Datetime("pinned_at")`, `Path:  "tags"`} {
		if !strings.Contains(pages, want) {
			t.Errorf("tags.go lacks %s:\n%s", want, pages)
		}
	}
	if got, _ := os.ReadFile(filepath.Join(root, "models", "tag.go")); string(got) != src {
		t.Error("the existing model was rewritten")
	}

	client.CommandArgs([]string{"make:tbtop-resource", "Ghost"}).AssertFailed().AssertErrorOutputContains("no table ghosts")

	// A model file without the model: refused before any file is written.
	if err := os.WriteFile(filepath.Join(root, "models", "article.go"), []byte("package models\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	client.CommandArgs([]string{"make:tbtop-resource", "Article"}).AssertFailed().AssertErrorOutputContains("declares no Article")
	if _, err := os.Stat(filepath.Join(root, "panel", "articles.go")); err == nil {
		t.Error("the pages were written before the refusal")
	}
	client.CommandArgs([]string{"make:tbtop-resource", "func"}).AssertFailed().AssertErrorOutputContains("is not a Go type name")
	client.CommandArgs([]string{"make:tbtop-resource", "Tag", "--dir", "my-panel"}).AssertFailed().AssertErrorOutputContains("is not a Go package name")
}
