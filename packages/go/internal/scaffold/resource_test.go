package scaffold

import (
	"go/format"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestKindOf(t *testing.T) {
	cases := map[string]struct {
		kind   Kind
		length int
	}{
		"varchar(120)": {KindString, 120}, "character varying(64)": {KindString, 64}, "varchar": {KindString, 0},
		"text": {KindText, 0}, "longtext": {KindText, 0},
		"integer": {KindInteger, 0}, "bigint unsigned": {KindInteger, 0}, "int8": {KindInteger, 0},
		"tinyint(1)": {KindBoolean, 0}, "boolean": {KindBoolean, 0}, "bool": {KindBoolean, 0},
		"numeric": {KindDecimal, 0}, "decimal(8,2)": {KindDecimal, 0}, "double precision": {KindDecimal, 0},
		"date": {KindDate, 0}, "datetime": {KindDatetime, 0}, "timestamp without time zone": {KindDatetime, 0},
		"timestamptz": {KindDatetime, 0}, "time": {KindTime, 0}, "jsonb": {KindJSON, 0}, "blob": {KindOther, 0},
		"uuid": {KindOther, 0}, "tinytext": {KindText, 0}, "mediumint": {KindInteger, 0},
		"point": {KindOther, 0}, "interval": {KindOther, 0}, "serial": {KindInteger, 0},
	}
	for sqlType, want := range cases {
		if kind, length := KindOf(sqlType); kind != want.kind || length != want.length {
			t.Errorf("KindOf(%q) = %s %d, want %s %d", sqlType, kind, length, want.kind, want.length)
		}
	}
}

func TestNames(t *testing.T) {
	n := (&Resource{Model: "BlogPost"}).Names()
	want := Names{One: "blogPost", Many: "blogPosts", Path: "blog-posts", Param: "blog_post", Route: "blog-posts",
		Label: "Blog posts", LabelOne: "blog post", File: "blog_posts.go", ModelFile: "blog_post.go", Input: "BlogPostInput", InputValue: "in"}
	if n != want {
		t.Errorf("Names = %+v", n)
	}
	if got := (&Resource{Model: "Category"}).Names(); got.Many != "categories" || got.Label != "Categories" {
		t.Errorf("Category: %+v", got)
	}
	if Pascal("author_id") != "AuthorID" || Pascal("cover_url") != "CoverURL" || TableOf("Person") != "people" {
		t.Error("Pascal or TableOf")
	}
}

func article() *Resource {
	return &Resource{Model: "Article", Table: "articles", Module: "app", Group: "Content", Columns: []Column{
		{Name: "id", Kind: KindInteger, Primary: true, AutoIncrement: true},
		{Name: "title", Kind: KindString, Length: 200},
		{Name: "slug", Kind: KindString, Unique: true},
		{Name: "email", Kind: KindString, Nullable: true},
		{Name: "body", Kind: KindText, Nullable: true},
		{Name: "published", Kind: KindBoolean, HasDefault: true},
		{Name: "rating", Kind: KindDecimal, Nullable: true},
		{Name: "meta", Kind: KindJSON, Nullable: true},
		{Name: "author_id", Kind: KindInteger, Nullable: true, Foreign: &Foreign{Table: "users", Column: "id", Model: "User", Label: "name", Relation: "author"}},
		{Name: "tag_id", Kind: KindInteger, Foreign: &Foreign{Table: "tags", Column: "id", Label: "id"}},
		{Name: "password", Kind: KindString},
		{Name: "deleted_at", Kind: KindDatetime, Nullable: true},
		{Name: "created_at", Kind: KindDatetime, Nullable: true},
		{Name: "updated_at", Kind: KindDatetime, Nullable: true},
	}}
}

func TestPagesFile(t *testing.T) {
	r := article()
	src, err := format.Source(r.PagesFile("panel"))
	if err != nil {
		t.Fatalf("does not parse: %v\n%s", err, r.PagesFile("panel"))
	}
	got := string(src)
	for _, want := range []string{
		`Title     string   ` + "`json:\"title\"`",
		`s.Text("title").Label("Title").Required().Rules("max:200")`,
		`s.Slug("slug").FromField("title").Label("Slug").Required().Rules("max:255", "unique:articles,slug"+ignore)`,
		`ignore = "," + admin.ToString(id) + ",id"`,
		`s.Text("email").Label("Email").Rules("nullable", "email", "max:255")`,
		`s.Boolean("published").Label("Published")`,
		`s.Relation("author_id").Searchable().From(model.Query[models.User](), "name").Label("Author").Rules("nullable")`,
		`s.Number("tag_id").Label("Tag").Required().Rules("integer", "exists:tags,id")`,
		`// TODO meta: a json column`,
		`admin.Col("author.name").Label("Author").Sortable().Searchable()`,
		`Nav:   &admin.NavEntry{Label: "Articles", Icon: "file-text", Group: "Content"}`,
		`return page.URL("articles.edit", article.ID)`,
		`Path:  "articles/{article}/edit"`,
		`model.Find[models.Article](page, page.Params["article"])`,
		`values["created_at"], values["updated_at"] = time.Now(), time.Now()`,
		`return s.SoftDeletes(table, admin.SQLSoftDeletes{Table: "articles"}), nil`,
		`db.Values{"deleted_at": date.Now(ctx)}`,
		`func bulkDeleteArticles(`,
	} {
		if !strings.Contains(got, want) {
			t.Errorf("missing %s", want)
		}
	}
	for _, unwanted := range []string{`"password"`, `Password`, `"created_at": in.`, `Meta `} {
		if strings.Contains(got, unwanted) {
			t.Errorf("has %s", unwanted)
		}
	}
	if calls := r.PageCalls(); strings.Join(calls, ",") != "articlesPage(),articleCreatePage(),articleEditPage()" {
		t.Errorf("PageCalls = %v", calls)
	}
}

func TestPagesFileWithoutSoftDeletesOrUniques(t *testing.T) {
	r := &Resource{Model: "Tag", Table: "tags", Module: "example.com/shop", NoNav: true, Columns: []Column{
		{Name: "id", Kind: KindInteger, Primary: true, AutoIncrement: true},
		{Name: "name", Kind: KindString},
	}}
	src, err := format.Source(r.PagesFile("admin"))
	if err != nil {
		t.Fatal(err)
	}
	got := string(src)
	for _, want := range []string{"package admin", `"example.com/shop/models"`, "model.Delete(ctx, &tag)", "tags.Delete(ctx)", "func tagForm(s *admin.S, page *admin.PageCtx, _ any)", "return table, nil"} {
		if !strings.Contains(got, want) {
			t.Errorf("missing %s in\n%s", want, got)
		}
	}
	for _, unwanted := range []string{"Nav:", `"time"`, "ignore", "SoftDeletes"} {
		if strings.Contains(got, unwanted) {
			t.Errorf("has %s", unwanted)
		}
	}
}

func TestModelFileRoundTrips(t *testing.T) {
	r := article()
	r.Table = "news_articles"
	src, err := format.Source(r.ModelFile())
	if err != nil {
		t.Fatalf("does not parse: %v\n%s", err, r.ModelFile())
	}
	for _, want := range []string{
		"ID ", "AuthorID  *int64", "Published bool", "`json:\"published\" db:\",default\"`",
		"Meta      *db.JSON[map[string]any]",
		"Author *User `json:\"author,omitzero\" model:\"belongs_to,foreign_key=author_id\"`",
		`func (Article) TableName() string { return "news_articles" }`,
	} {
		if !strings.Contains(squashSpaces(string(src)), squashSpaces(want)) {
			t.Errorf("missing %s in\n%s", want, src)
		}
	}

	dir := t.TempDir()
	if err := os.WriteFile(filepath.Join(dir, "article.go"), src, 0o644); err != nil {
		t.Fatal(err)
	}
	models, err := Models(dir)
	if err != nil {
		t.Fatal(err)
	}
	m := models["news_articles"]
	if m == nil || m.Name != "Article" {
		t.Fatalf("Models = %+v", models)
	}
	if m.Relation("author_id") != "author" {
		t.Errorf("Relation(author_id) = %q", m.Relation("author_id"))
	}
	cols := m.Columns()
	if cols[0].Name != "id" || !cols[0].Primary || cols[0].Kind != KindInteger {
		t.Errorf("id column: %+v", cols[0])
	}
	for _, c := range cols {
		if c.Name == "rating" && (c.Kind != KindDecimal || !c.Nullable) {
			t.Errorf("rating: %+v", c)
		}
		if c.Name == "author" {
			t.Error("the relation field became a column")
		}
	}
}

func squashSpaces(s string) string { return strings.Join(strings.Fields(s), " ") }
