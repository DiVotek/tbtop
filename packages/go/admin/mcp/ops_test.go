package mcp_test

import (
	"encoding/json"
	"path/filepath"
	"strings"
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/mcp"
	laravel "go.laravel.com"
	"go.laravel.com/db"
	"go.laravel.com/db/sqlite"
	"go.laravel.com/laraveltest"
	"go.laravel.com/web"
)

type post struct {
	ID    int                           `db:"id" json:"id"`
	Title *string                       `db:"title" json:"title" desc:"The headline."`
	Views int                           `db:"views" json:"views"`
	Tags  []tag                         `db:"-" json:"tags"`
	Meta  jsonColumn[map[string]string] `db:"-" json:"meta,omitempty"`
}

type tag struct {
	Name string `db:"name" json:"name"`
}

// jsonColumn writes its V, as a JSON column wrapper does.
type jsonColumn[T any] struct{ V T }

func (j jsonColumn[T]) MarshalJSON() ([]byte, error) { return json.Marshal(j.V) }

type listPosts struct {
	mcp.List
}

type publishPost struct {
	ID   int    `json:"id" mcp:"required" desc:"The post to publish."`
	Note string `json:"note,omitempty"`
}

var postFields = mcp.Fields{
	{Name: "id", Type: "id", Column: "posts.id"},
	{Name: "title", Column: "posts.title"},
	{Name: "views", Type: "number", Column: "posts.views"},
	{Name: "tags.name", Related: &mcp.Related{Table: "post_tags", Key: "post_id", Outer: "posts.id",
		Scope: func(q *db.Query) *db.Query { return q.WhereNe("post_tags.name", "hidden") }}},
}

// blogOps is a small blog's registry: posts to list (filtered by the agent)
// and to publish, under one namespace with a line of its own.
func blogOps(published *[]int) []mcp.Op {
	return []mcp.Op{
		mcp.NewOp("blog.posts.list", "List posts, newest first.", mcp.Reads,
			func(r *web.Request, in listPosts) (mcp.Page[post], error) {
				q, err := postFields.Apply(db.Table("posts"), in.List, "posts.id")
				if err != nil {
					return mcp.Page[post]{}, err
				}
				var rows []post
				if err := q.GetInto(r.Context(), &rows); err != nil {
					return mcp.Page[post]{}, err
				}
				for i := range rows {
					if err := db.Table("post_tags").Select("name").WhereEq("post_id", rows[i].ID).OrderBy("name").GetInto(r.Context(), &rows[i].Tags); err != nil {
						return mcp.Page[post]{}, err
					}
				}

				return mcp.PageOf(rows, in.List), nil
			}).WithFields(postFields),
		mcp.NewOp("blog.posts.publish", "Publish a post.\nIts readers are notified.", mcp.Writes,
			func(_ *web.Request, in publishPost) (map[string]any, error) {
				if in.ID == 404 {
					return nil, &admin.HTTPError{Status: 422, Body: map[string]any{"errors": map[string]any{"id": []any{"No such post."}}}}
				}
				*published = append(*published, in.ID)

				return map[string]any{"published": in.ID}, nil
			}),
	}
}

func blogClient(t *testing.T, published *[]int) *laraveltest.Client {
	t.Helper()
	p := panel("posts")
	client := laraveltest.New(t, laravel.Options{
		Drivers: []db.Driver{sqlite.Driver},
		Packages: []laravel.Package{
			admin.New(p),
			mcp.New(p, mcp.Config{
				Authenticate: func(r *web.Request) any {
					if user := r.Header.Get("X-User"); user != "" {
						return user
					}

					return nil
				},
				ReadOnly:   func(_ *web.Request, user any) bool { return user == "reader" },
				Ops:        blogOps(published),
				Namespaces: []mcp.Namespace{{Path: "blog", Description: "The blog. Posts and their tags."}, {Path: "blog.posts", Description: "Posts."}},
			}),
		},
	}, laraveltest.Env(map[string]string{"DATABASE_URL": "sqlite://" + filepath.Join(t.TempDir(), "app.sqlite")}))
	for _, sql := range []string{
		"create table posts (id integer primary key, title text, views integer)",
		"create table post_tags (post_id integer, name text)",
		"insert into posts values (1, 'Wool socks', 10), (2, 'Linen shirts', 50), (3, 'Wool hats', 90), (4, '100% cotton', 5), (5, null, 0)",
		"insert into post_tags values (1, 'wool'), (2, 'summer'), (3, 'wool'), (3, 'winter'), (4, 'hidden')",
	} {
		if _, err := db.Exec(client.Context(), sql); err != nil {
			t.Fatal(err)
		}
	}

	return client
}

func TestOpsAreCalledByPathAndFilteredByWhere(t *testing.T) {
	client := blogClient(t, &[]int{})
	cases := []struct{ name, args, want string }{
		{"all", `{}`, `[1,2,3,4,5]`},
		{"ne keeps a row without a value", `{where: {field: "title", op: "ne", value: "Wool hats"}}`, `[1,2,4,5]`},
		{"not contains keeps it too", `{where: {not: {field: "title", op: "contains", value: "wool"}}}`, `[2,4,5]`},
		{"eq", `{where: {field: "title", op: "eq", value: "Wool hats"}}`, `[3]`},
		{"any of contains and range", `{where: {any: [{field: "title", op: "contains", value: "linen"}, {field: "views", op: "between", value: [80, 100]}]}}`, `[2,3]`},
		{"not all", `{where: {not: {all: [{field: "title", op: "starts_with", value: "Wool"}, {field: "views", op: "gt", value: 50}]}}}`, `[1,2,4,5]`},
		{"related", `{where: {field: "tags.name", op: "in", value: ["wool", "winter"]}}`, `[1,3]`},
		{"related scope", `{where: {field: "tags.name", op: "eq", value: "hidden"}}`, `[]`},
		{"not related", `{where: {not: {field: "tags.name", op: "eq", value: "wool"}}}`, `[2,4,5]`},
		{"a percent is text", `{where: {field: "title", op: "contains", value: "100%"}}`, `[4]`},
		{"sort", `{sort: ["-views"]}`, `[3,2,1,4,5]`},
		{"limit", `{limit: 2, offset: 1}`, `[2,3]`},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			got := run(t, client, "editor", "return blog.posts.list("+c.args+").items.map(p => p.id)")
			if got.isError || toJSON(got.body["result"]) != c.want {
				t.Fatalf("want %s, got %s", c.want, got.text)
			}
		})
	}
}

func TestAListKeepsTheFieldsAskedForAndSaysWhenMoreFollow(t *testing.T) {
	client := blogClient(t, &[]int{})
	got := run(t, client, "editor", `return blog.posts.list({fields: ["title", "tags.name"], sort: ["id"], limit: 3})`)
	want := `{"items":[{"tags":[{"name":"wool"}],"title":"Wool socks"},{"tags":[{"name":"summer"}],"title":"Linen shirts"},{"tags":[{"name":"winter"},{"name":"wool"}],"title":"Wool hats"}],"more":true}`
	if toJSON(got.body["result"]) != want {
		t.Fatalf("got %s", got.text)
	}
}

func TestDescribePrintsOneLevelAtATime(t *testing.T) {
	client := blogClient(t, &[]int{})
	roots := run(t, client, "editor", `return describe()`).body["result"].(string)
	if !strings.Contains(roots, `describe("blog"): The blog.`) || strings.Contains(roots, "function") {
		t.Fatalf("roots: %s", roots)
	}
	blog := run(t, client, "editor", `return describe("blog")`).body["result"].(string)
	if !strings.Contains(blog, `describe("blog.posts"): Posts.`) {
		t.Fatalf("blog: %s", blog)
	}
	posts := run(t, client, "editor", `return describe("blog.posts")`).body["result"].(string)
	for _, want := range []string{
		"declare namespace blog.posts {",
		"function list(args?: listPosts): PageOfPost;",
		"function publish(args: publishPost): Record<string, any>;",
		"Publish a post.\n   * Its readers are notified. Changes data.",
		"  /** The post to publish. */\n  id: number;\n  note?: string;",
		"/** The headline. */\n  title: string | null;",
		"meta?: Record<string, string>;",
		"*   tags.name (string, related: matches when any related row does; does not sort)",
		"type Where =",
	} {
		if !strings.Contains(posts, want) {
			t.Fatalf("describe(\"blog.posts\") lacks %q:\n%s", want, posts)
		}
	}
	one := run(t, client, "editor", `return describe("blog.posts.publish")`).body["result"].(string)
	if !strings.Contains(one, "function publish(") || strings.Contains(one, "function list(") {
		t.Fatalf("one op: %s", one)
	}
}

func TestAWrongNameThrowsWithTheNearestNames(t *testing.T) {
	client := blogClient(t, &[]int{})
	for code, want := range map[string]string{
		`return blog.posts.lst()`:                                                 `blog.posts.lst is not in the registry. blog.posts has: blog.posts.list, blog.posts.publish`,
		`return blog.post.list()`:                                                 `blog.post is not in the registry. blog has: blog.posts`,
		`return describe("blog.pots")`:                                            `blog.pots is not in the registry. blog has: blog.posts`,
		`return blog.posts.list({limt: 2})`:                                       `takes no key \\\"limt\\\"; it takes: where, sort, fields, limit, offset.`,
		`return blog.posts.publish({})`:                                           `blog.posts.publish needs id.`,
		`return blog.posts.list({where: {field: "body", op: "eq", value: 1}})`:    `the fields are: id, title, views, tags.name.`,
		`return blog.posts.list({where: {field: "title", op: "like", value: 1}})`: `the operators are: eq, ne,`,
	} {
		got := run(t, client, "editor", code)
		if !got.isError || !strings.Contains(got.text, want) {
			t.Fatalf("%s: want %s, got %s", code, want, got.text)
		}
	}
}

func TestAReadOnlyCallerNeitherSeesNorCallsAWriteOp(t *testing.T) {
	published := []int{}
	client := blogClient(t, &published)
	if text := run(t, client, "reader", `return describe("blog.posts")`).text; strings.Contains(text, "publish") {
		t.Fatalf("a reader sees publish: %s", text)
	}
	got := run(t, client, "reader", `return blog.posts.publish({id: 1})`)
	if !got.isError || len(published) != 0 {
		t.Fatalf("a reader published: %s", got.text)
	}
	res := client.WithHeader("X-User", "reader").PostJSON("/api/blog/posts/publish", map[string]any{"id": 1})
	res.AssertStatus(403)
	if len(published) != 0 {
		t.Fatal("a reader published over HTTP")
	}
}

func TestEachOpIsAnHTTPRouteAtItsPath(t *testing.T) {
	published := []int{}
	client := blogClient(t, &published)
	res := client.WithHeader("X-User", "editor").PostJSON("/api/blog/posts/list", map[string]any{
		"where": map[string]any{"field": "views", "op": "gte", "value": 50}, "fields": []string{"id"},
	}).AssertOK()
	if strings.TrimSpace(res.Body) != `{"items":[{"id":2},{"id":3}],"more":false}` {
		t.Fatalf("list: %s", res.Body)
	}
	client.WithHeader("X-User", "editor").PostJSON("/api/blog/posts/publish", map[string]any{"id": 2}).AssertOK()
	if len(published) != 1 || published[0] != 2 {
		t.Fatalf("published %v", published)
	}
	refused := client.WithHeader("X-User", "editor").PostJSON("/api/blog/posts/publish", map[string]any{"id": 404})
	refused.AssertStatus(422)
	var body map[string]any
	_ = json.Unmarshal([]byte(refused.Body), &body)
	if body["errors"] == nil {
		t.Fatalf("422 without errors: %s", refused.Body)
	}
	client.WithHeader("X-User", "editor").PostJSON("/api/blog/posts/publish", map[string]any{"id": "two"}).AssertStatus(422)
	client.PostJSON("/api/blog/posts/list", map[string]any{}).AssertStatus(401)
	described := client.WithHeader("X-User", "editor").PostJSON("/api/admin/mcp/describe", map[string]any{"path": "blog.posts"}).AssertOK()
	if !strings.Contains(described.Body, "function publish(") {
		t.Fatalf("describe over HTTP: %s", described.Body)
	}
}

func TestOpsTurnRunOnAndItsDescriptionNamesTheRoots(t *testing.T) {
	client := blogClient(t, &[]int{})
	res := client.WithHeader("X-User", "editor").PostJSON("/api/admin/mcp", rpc("tools/list", nil)).AssertOK()
	if !strings.Contains(res.Body, `"name":"run"`) || !strings.Contains(res.Body, `- blog: The blog.`) || !strings.Contains(res.Body, "declare function describe") {
		t.Fatalf("run lacks the registry: %s", res.Body)
	}
}

func TestARegistryThatCannotServeDoesNotStart(t *testing.T) {
	call := func(*web.Request, map[string]any) (any, error) { return nil, nil }
	for name, config := range map[string]mcp.Config{
		"twice":           {Ops: []mcp.Op{{Path: "blog.posts.list", Call: call}, {Path: "blog.posts.list", Call: call}}},
		"admin root":      {Ops: []mcp.Op{{Path: "admin.posts.list", Call: call}}},
		"one segment":     {Ops: []mcp.Op{{Path: "list", Call: call}}},
		"snake case":      {Ops: []mcp.Op{{Path: "blog.posts.make_draft", Call: call}}},
		"op and level":    {Ops: []mcp.Op{{Path: "blog.posts", Call: call}, {Path: "blog.posts.list", Call: call}}},
		"empty namespace": {Ops: []mcp.Op{{Path: "blog.posts.list", Call: call}}, Namespaces: []mcp.Namespace{{Path: "shop"}}},
	} {
		config.Authenticate = func(*web.Request) any { return "u" }
		if err := start(mcp.New(panel(), config)); err == nil {
			t.Fatalf("%s: started", name)
		}
	}
}

func TestAnOpFromASchemaIsDescribedFromIt(t *testing.T) {
	p := panel("posts")
	client := laraveltest.New(t, laravel.Options{Packages: []laravel.Package{
		admin.New(p),
		mcp.New(p, mcp.Config{
			Authenticate: func(*web.Request) any { return "u" },
			Ops: []mcp.Op{{Path: "blog.tags.rename", Description: "Rename a tag.", Writes: true,
				Input: map[string]any{"type": "object", "required": []string{"id"}, "properties": map[string]any{
					"id":   map[string]any{"type": "integer", "description": "The tag."},
					"name": map[string]any{"type": []string{"string", "null"}},
				}},
				Call: func(_ *web.Request, args map[string]any) (any, error) { return args, nil }}},
		}),
	}})
	text := run(t, client, "u", `return describe("blog.tags")`).body["result"].(string)
	if !strings.Contains(text, "function rename(args: {\n    /** The tag. */\n    id: number;\n    name?: string | null;\n  }): any;") {
		t.Fatalf("got %s", text)
	}
}
