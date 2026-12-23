package mcp_test

import (
	"context"
	"encoding/json"
	"fmt"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/mcp"
	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/db"
	"go.laravel.com/db/sqlite"
	"go.laravel.com/laraveltest"
	"go.laravel.com/web"
)

type post struct {
	ID    int                           `db:"id" json:"id"`
	Title *string                       `db:"title" json:"title" desc:"The headline."`
	Views *int                          `db:"views" json:"views"`
	Tags  []tag                         `db:"-" json:"tags"`
	Meta  jsonColumn[map[string]string] `db:"-" json:"meta,omitempty"`
	Score decimal                       `db:"-" json:"score"`
	Stats struct {
		Words   int `json:"words"`
		Reading struct {
			Minutes int `json:"minutes"`
		} `json:"reading"`
	} `db:"-" json:"stats"`
	counted `db:"-"`
}

// counted is embedded: its views key is post's own, as encoding/json has it.
type counted struct {
	Views  string `json:"views"`
	Shares int    `json:"shares"`
}

// decimal writes itself as text, as a decimal type does.
type decimal struct{ units int64 }

func (d decimal) MarshalJSON() ([]byte, error) { return json.Marshal(fmt.Sprint(d.units)) }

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
	{Name: "tags.name", Column: "post_tags.name", Related: &mcp.Related{Table: "post_tags", Key: "post_id", Outer: "posts.id",
		Scope: func(q *db.Query) *db.Query { return q.WhereNe("post_tags.name", "hidden") }}},
}

// blogOps is a small blog's registry: posts to list (filtered by the agent)
// and to publish, under namespaces with a line of their own; publishing
// goes through a middleware that refuses "intern" and logs every call.
func blogOps(published *[]int, calls *[]string) func(o *mcp.Ops) {
	logCalls := mcp.MiddlewareFunc(func(c *mcp.Call, next mcp.Next) (any, error) {
		*calls = append(*calls, c.Path)

		return next(c)
	})
	editorsOnly := mcp.MiddlewareFunc(func(c *mcp.Call, next mcp.Next) (any, error) {
		if c.Request.Header.Get("X-User") == "intern" && c.Writes {
			return nil, &admin.HTTPError{Message: "Editors only."} // no Status: forbidden
		}

		return next(c)
	})

	return func(o *mcp.Ops) {
		o.Prefix("blog").Describe("The blog. Posts and their tags.").Middleware(logCalls).Group(func(o *mcp.Ops) {
			o.Prefix("posts").Describe("Posts.").Middleware(editorsOnly).Group(func(o *mcp.Ops) { posts(o, published) })
			o.Prefix("trash").Describe("Deleted posts.").Group(func(o *mcp.Ops) {
				o.Write("empty", "Delete the trashed posts for good.", func(_ *web.Request, _ struct{}) (bool, error) { return true, nil })
			})
		})
	}
}

func posts(o *mcp.Ops, published *[]int) {
	o.Read("list", "List posts, newest first.",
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
		}).WithFields(postFields)
	o.Write("publish", "Publish a post.\nIts readers are notified.",
		func(_ *web.Request, in publishPost) (map[string]any, error) {
			if in.ID == 404 {
				return nil, &admin.HTTPError{Status: 422, Body: map[string]any{"errors": map[string]any{"id": []any{"No such post."}}}}
			}
			*published = append(*published, in.ID)

			return map[string]any{"published": in.ID}, nil
		})
}

func blogClient(t *testing.T, published *[]int) *laraveltest.Client {
	t.Helper()

	return blogClientLogging(t, published, &[]string{})
}

func blogClientLogging(t *testing.T, published *[]int, calls *[]string) *laraveltest.Client {
	t.Helper()
	p := panel("posts")
	user := func(r *web.Request) any {
		if user := r.Header.Get("X-User"); user != "" {
			return user
		}

		return nil
	}
	reader := func(_ *web.Request, user any) bool { return user == "reader" }
	ops := blogOps(published, calls)
	client := laraveltest.New(t, laravel.Options{
		Drivers: []db.Driver{sqlite.Driver},
		Packages: []laravel.Package{
			admin.New(p),
			mcp.New(p, mcp.Config{Authenticate: user, ReadOnly: reader, Ops: ops}),
			mcp.NewAPI(mcp.APIConfig{Authenticate: user, ReadOnly: reader, Ops: ops}),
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

// Text is text in contains (a % or _ matches only itself), and not keeps a
// row without a value whatever it negates.
func TestWhereTakesTextAsTextAndNotKeepsARowWithoutAValue(t *testing.T) {
	client := blogClient(t, &[]int{})
	if _, err := db.Exec(client.Context(), "insert into posts values (6, '100x cotton', null), (7, 'a_b!', null), (8, 'axb', null)"); err != nil {
		t.Fatal(err)
	}
	cases := []struct{ name, args, want string }{
		{"a percent", `{where: {field: "title", op: "contains", value: "100%"}}`, `[4]`},
		{"an underscore", `{where: {field: "title", op: "starts_with", value: "a_"}}`, `[7]`},
		{"the escape character", `{where: {field: "title", op: "contains", value: "b!"}}`, `[7]`},
		{"not an underscore", `{where: {not: {field: "title", op: "contains", value: "_"}}}`, `[1,2,3,4,5,6,8]`},
		{"not gt", `{where: {not: {field: "views", op: "gt", value: 10}}}`, `[1,4,5,6,7,8]`},
		{"not between", `{where: {not: {field: "views", op: "between", value: [5, 50]}}}`, `[3,5,6,7,8]`},
		{"not ne", `{where: {not: {field: "views", op: "ne", value: 10}}}`, `[1]`},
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
	index := run(t, client, "editor", `return describe("blog.posts")`).body["result"].(string)
	for _, want := range []string{
		"declare namespace blog.posts {",
		"  function list(args?: listPosts): PageOfPost; // List posts",
		"  function publish(args: publishPost): Record<string, any>; // Publish a post. Changes data.",
		`describe(["blog.posts.list", …])`,
	} {
		if !strings.Contains(index, want) {
			t.Fatalf("describe(\"blog.posts\") lacks %q:\n%s", want, index)
		}
	}
	if strings.Contains(index, "interface ") || strings.Contains(index, "Its readers are notified") {
		t.Fatalf("a namespace's level declares its types:\n%s", index)
	}
	posts := run(t, client, "editor", `return describe(["blog.posts.list", "blog.posts.publish"])`).body["result"].(string)
	for _, want := range []string{
		"declare namespace blog.posts {",
		"function list(args?: listPosts): PageOfPost;",
		"function publish(args: publishPost): Record<string, any>;",
		"Publish a post.\n   * Its readers are notified. Changes data.",
		"  /** The post to publish. */\n  id: number;\n  note?: string;",
		"/** The headline. */\n  title: string | null;",
		"meta?: Record<string, string>;",
		"  score: string;\n",
		"  stats: {\n    words: number;\n    reading: {\n      minutes: number;\n    };\n  };\n  shares: number;\n}",
		"*   tags.name (string, related: matches when any related row does; does not sort)",
		"type Where =",
	} {
		if !strings.Contains(posts, want) {
			t.Fatalf("describe of both lacks %q:\n%s", want, posts)
		}
	}
	if got := run(t, client, "editor", `return describe(["blog.posts.list", "blog.posts"])`); !got.isError || !strings.Contains(got.text, "blog.posts is a namespace") {
		t.Fatalf("a namespace in the list: %s", got.text)
	}
	if got := run(t, client, "editor", `return describe(["blog.posts.list", ""])`); !got.isError || !strings.Contains(got.text, "none of them empty") {
		t.Fatalf("an empty name in the list: %s", got.text)
	}
	if strings.Count(posts, "  views: number | null;") != 1 || strings.Contains(posts, "views: string") {
		t.Fatalf("the embedded views key is not post's own:\n%s", posts)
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
		`return blog.posts.list({limt: 2})`:                                       `takes no key \\\"limt\\\"; it takes: where, sort, fields, limit, offset, total.`,
		`return blog.posts.publish({})`:                                           `blog.posts.publish needs id.`,
		`return blog.posts.list({where: {field: "body", op: "eq", value: 1}})`:    `the fields are: id, title, views, tags.name.`,
		`return blog.posts.list({fields: ["titel"]})`:                             `fields: an item has no titel; it has: id, title, views, tags,`,
		`return blog.posts.list({fields: ["tags.nam"]})`:                          `fields: an item has no nam; it has: name.`,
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
	// A namespace of writes only is not there for a reader: not in describe,
	// not as a nearest name, not as a level to describe.
	for code, asked := range map[string]string{`return describe("blog")`: "", `return blog.tras`: "blog.tras", `return describe("blog.trash")`: "blog.trash"} {
		text := run(t, client, "reader", code).text
		if asked != "" {
			text = strings.ReplaceAll(text, asked, "") // the path the reader wrote, echoed
		}
		if strings.Contains(text, "trash") {
			t.Fatalf("%s: a reader sees trash: %s", code, text)
		}
	}
	if text := run(t, client, "editor", `return describe("blog")`).text; !strings.Contains(text, "trash") {
		t.Fatalf("an editor misses trash: %s", text)
	}
	got := run(t, client, "reader", `return blog.posts.publish({id: 1})`)
	if !got.isError || !strings.Contains(got.text, "not in the registry") || len(published) != 0 {
		t.Fatalf("a reader published: %s", got.text)
	}
	res := client.WithHeader("X-User", "reader").PostJSON("/api/blog/posts/publish", map[string]any{"id": 1})
	res.AssertStatus(404)
	if len(published) != 0 {
		t.Fatal("a reader published over HTTP")
	}
}

func TestAGroupsMiddlewareWrapsEachCallInAScriptAndOverHTTP(t *testing.T) {
	published, calls := []int{}, []string{}
	client := blogClientLogging(t, &published, &calls)
	got := run(t, client, "intern", `
		const listed = blog.posts.list({ fields: ["id"], limit: 1 }).items.length;
		try { blog.posts.publish({ id: 1 }); } catch (e) { return [listed, e.message]; }`)
	if !strings.HasPrefix(toJSON(got.body["result"]), `[1,`) || !strings.Contains(toJSON(got.body["result"]), "Editors only.") || len(published) != 0 {
		t.Fatalf("got %s, published %v", toJSON(got.body["result"]), published)
	}
	client.WithHeader("X-User", "intern").PostJSON("/api/blog/posts/publish", map[string]any{"id": 1}).AssertStatus(403)
	client.WithHeader("X-User", "editor").PostJSON("/api/blog/posts/publish", map[string]any{"id": 1}).AssertOK()
	if strings.Join(calls, " ") != "blog.posts.list blog.posts.publish blog.posts.publish blog.posts.publish" || len(published) != 1 {
		t.Fatalf("calls %v, published %v", calls, published)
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
	described := client.WithHeader("X-User", "editor").PostJSON("/api/describe", map[string]any{"path": "blog.posts"}).AssertOK()
	if !strings.Contains(described.Body, "function publish(") {
		t.Fatalf("describe over HTTP: %s", described.Body)
	}
	both := client.WithHeader("X-User", "editor").PostJSON("/api/describe", map[string]any{"path": []any{"blog.posts.list", "blog.posts.publish"}}).AssertOK()
	if !strings.Contains(both.Body, "interface publishPost") || !strings.Contains(both.Body, "interface listPosts") {
		t.Fatalf("describe of two over HTTP: %s", both.Body)
	}
	for _, path := range [][]any{{}, {1}, {"blog.posts.list,blog.posts.publish"}} {
		if got := client.WithHeader("X-User", "editor").PostJSON("/api/describe", map[string]any{"path": path}); got.Status == 200 {
			t.Fatalf("describe %v over HTTP answered %s", path, got.Body)
		}
	}
}

func TestOpsTurnRunOnAndItsDescriptionNamesTheRoots(t *testing.T) {
	client := blogClient(t, &[]int{})
	res := client.WithHeader("X-User", "editor").PostJSON("/api/admin/mcp", rpc("tools/list", nil)).AssertOK()
	if !strings.Contains(res.Body, `"name":"run"`) || !strings.Contains(res.Body, `- blog: The blog.`) || !strings.Contains(res.Body, "declare function describe") {
		t.Fatalf("run lacks the registry: %s", res.Body)
	}
}

func TestRunWithOnlyOpsDescribesNoAdminObject(t *testing.T) {
	p := panel("posts")
	client := laraveltest.New(t, laravel.Options{Packages: []laravel.Package{
		admin.New(p),
		mcp.New(p, mcp.Config{Authenticate: func(*web.Request) any { return "u" }, NoPanelTools: true, Ops: blogOps(&[]int{}, &[]string{})}),
	}})
	res := client.PostJSON("/api/admin/mcp", rpc("tools/list", nil)).AssertOK()
	if strings.Contains(res.Body, "admin panel") || strings.Contains(res.Body, "declare const admin") ||
		!strings.Contains(res.Body, "The operations live in namespaces") || !strings.Contains(res.Body, "- blog: The blog.") {
		t.Fatalf("got %s", res.Body)
	}
}

// The API is a package of its own: one API for two MCP servers, a public
// MCP server beside a public API under a prefix with its own sign-in and
// middleware, and two APIs on one path do not start.
func TestAnAPIServesOperationsApartFromTheMCPServers(t *testing.T) {
	admins, crm, public := panel("posts"), &admin.Panel{ID: "crm", Prefix: "/crm", AllowGuests: true}, &admin.Panel{ID: "shop", Prefix: "/shop", AllowGuests: true}
	staff := func(*web.Request) any { return "u" }
	guest := func(*web.Request) any { return "guest" }
	everyoneReads := func(*web.Request, any) bool { return true }
	stamped := mcp.MiddlewareFunc(func(c *mcp.Call, next mcp.Next) (any, error) {
		value, err := next(c)

		return map[string]any{"via": "shop", "value": value}, err
	})
	blog := blogOps(&[]int{}, &[]string{})
	packages := []laravel.Package{
		admin.New(admins, crm, public),
		mcp.New(admins, mcp.Config{Authenticate: staff, Ops: blog}),
		mcp.New(crm, mcp.Config{Authenticate: staff, Ops: blog}),
		mcp.NewAPI(mcp.APIConfig{Authenticate: staff, Ops: blog}),
		mcp.New(public, mcp.Config{Authenticate: guest, ReadOnly: everyoneReads, Ops: blog}),
		mcp.NewAPI(mcp.APIConfig{Prefix: "shop", Authenticate: guest, ReadOnly: everyoneReads, Middleware: []mcp.Middleware{stamped}, Ops: blog}),
	}
	client := laraveltest.New(t, laravel.Options{Packages: packages})
	client.PostJSON("/api/blog/posts/publish", map[string]any{"id": 1}).AssertOK()
	client.PostJSON("/api/shop/blog/posts/publish", map[string]any{"id": 1}).AssertStatus(404) // the public API only reads
	if res := client.PostJSON("/api/shop/describe", map[string]any{"path": "blog.posts"}).AssertOK(); !strings.Contains(res.Body, "function list(") || strings.Contains(res.Body, "function publish(") {
		t.Fatalf("the public API's describe: %s", res.Body)
	}
	for _, endpoint := range []string{"/api/admin/mcp", "/api/crm/mcp", "/api/shop/mcp"} {
		client.PostJSON(endpoint, rpc("tools/list", nil)).AssertOK()
	}
	twice := append(slices.Clone(packages), mcp.NewAPI(mcp.APIConfig{Authenticate: staff, Ops: blog}))
	if _, err := laravel.New(laravel.Options{Config: laraveltest.Config(), Env: config.NewEnv(nil), Packages: twice}); err == nil {
		t.Fatal("two APIs serving /api/blog/posts/list started")
	}
}

// An API's own middleware wraps each call, outside the groups'.
func TestAnAPIsMiddlewareWrapsItsCalls(t *testing.T) {
	stamped := mcp.MiddlewareFunc(func(c *mcp.Call, next mcp.Next) (any, error) {
		value, err := next(c)

		return map[string]any{"path": c.Path, "value": value}, err
	})
	client := laraveltest.New(t, laravel.Options{Packages: []laravel.Package{
		mcp.NewAPI(mcp.APIConfig{Authenticate: func(*web.Request) any { return "u" }, Middleware: []mcp.Middleware{stamped}, Ops: blogOps(&[]int{}, &[]string{})}),
	}})
	res := client.PostJSON("/api/blog/posts/publish", map[string]any{"id": 3}).AssertOK()
	var got map[string]any
	if json.Unmarshal([]byte(res.Body), &got) != nil || toJSON(got) != `{"path":"blog.posts.publish","value":{"published":3}}` {
		t.Fatalf("got %s", res.Body) // keys in any order: the map's
	}
}

func TestARegistryThatCannotServeDoesNotStart(t *testing.T) {
	call := func(*web.Request, map[string]any) (any, error) { return nil, nil }
	ops := func(paths ...string) func(o *mcp.Ops) {
		return func(o *mcp.Ops) {
			for _, path := range paths {
				o.AddRead(mcp.Op{Path: path, Call: call})
			}
		}
	}
	for name, config := range map[string]mcp.Config{
		"twice":        {Ops: ops("blog.posts.list", "blog.posts.list")},
		"admin root":   {Ops: ops("admin.posts.list")},
		"one segment":  {Ops: ops("list")},
		"snake case":   {Ops: ops("blog.posts.make_draft")},
		"op and level": {Ops: ops("blog.posts", "blog.posts.list")},
		"no call":      {Ops: func(o *mcp.Ops) { o.Prefix("blog").AddRead(mcp.Op{Path: "list"}) }},
		"a JS global":  {Ops: ops("parseInt.list")},
		"a JS name":    {Ops: ops("constructor.list")},
		"two lines": {Ops: func(o *mcp.Ops) {
			o.Prefix("blog").Describe("The blog.").AddRead(mcp.Op{Path: "list", Call: call})
			o.Prefix("blog").Describe("Posts and tags.").AddRead(mcp.Op{Path: "get", Call: call})
		}},
		"top describe": {Ops: func(o *mcp.Ops) { o.Describe("Everything.").AddRead(mcp.Op{Path: "blog.list", Call: call}) }},
	} {
		config.Authenticate = func(*web.Request) any { return "u" }
		if err := start(mcp.New(panel(), config)); err == nil {
			t.Fatalf("%s: started", name)
		}
	}
}

func TestAnOpFromASchemaIsDescribedAndCheckedFromIt(t *testing.T) {
	p := panel("posts")
	client := laraveltest.New(t, laravel.Options{Packages: []laravel.Package{
		admin.New(p),
		mcp.New(p, mcp.Config{
			Authenticate: func(*web.Request) any { return "u" },
			Ops: func(o *mcp.Ops) {
				o.Prefix("blog.tags").AddWrite(mcp.Op{Path: "rename", Description: "Rename a tag.",
					Input: map[string]any{"type": "object", "required": []string{"id"}, "properties": map[string]any{
						"id":   map[string]any{"type": "integer", "description": "The tag."},
						"name": map[string]any{"type": []string{"string", "null"}},
					}},
					Call: func(_ *web.Request, args map[string]any) (any, error) { return args, nil }})
				o.Prefix("blog.tags").AddRead(mcp.Op{Path: "get", Description: "One tag.",
					Input: map[string]any{"type": "object", "properties": map[string]any{"id": map[string]any{"type": "integer"}}},
					Call:  func(_ *web.Request, args map[string]any) (any, error) { return args, nil }}).Returns[[]struct {
					ID   int64  `json:"id"`
					Name string `json:"name" desc:"Its label."`
				}]()
			},
		}),
	}})
	if index := run(t, client, "u", `return describe("blog.tags")`).body["result"].(string); !strings.Contains(index, "function get(args?: {id?}): ({…})[];") {
		t.Fatalf("the index hides that get answers a list:\n%s", index)
	}
	text := run(t, client, "u", `return describe(["blog.tags.rename", "blog.tags.get"])`).body["result"].(string)
	if !strings.Contains(text, "function rename(args: {\n    /** The tag. */\n    id: number;\n    name?: string | null;\n  }): any;") || !strings.Contains(text, "/** Its label. */\n  name: string;") {
		t.Fatalf("got %s", text)
	}
	for code, want := range map[string]string{
		`return blog.tags.rename({id: 1, nmae: "x"})`: `; it takes: id, name.`,
		`return blog.tags.rename({name: "x"})`:        `blog.tags.rename needs id.`,
	} {
		if got := run(t, client, "u", code); !got.isError || !strings.Contains(got.text, want) {
			t.Fatalf("%s: want %s, got %s", code, want, got.text)
		}
	}
	if got := run(t, client, "u", `return blog.tags.rename({id: 7})`); got.isError {
		t.Fatalf("a good call is refused: %s", got.text)
	}
}

func TestAProjectedItemKeepsA64BitIDExact(t *testing.T) {
	kept, err := mcp.Project(struct {
		ID   int64  `json:"id"`
		Name string `json:"name"`
	}{9007199254740993, "x"}, []string{"id"})
	if raw, _ := json.Marshal(kept); err != nil || string(raw) != `{"id":9007199254740993}` {
		t.Fatalf("got %s %v", raw, err)
	}
}

// Beside the namespaces, describe reaches the panel's tools: describe()
// names admin and describe("admin") declares them as the run description does.
func TestDescribeReachesThePanelsToolsToo(t *testing.T) {
	p := panel("posts")
	client := laraveltest.New(t, laravel.Options{Packages: []laravel.Package{
		admin.New(p),
		mcp.New(p, mcp.Config{
			Authenticate: func(*web.Request) any { return "u" },
			Tools:        []mcp.Tool{{Name: "site_save", Description: "Save a value.", Call: func(*web.Request, map[string]any) (any, error) { return nil, nil }}},
			Ops: func(o *mcp.Ops) {
				o.Prefix("blog").Read("count", "Count posts.", func(*web.Request, struct{}) (int, error) { return 3, nil })
			},
		}),
	}})
	if roots := run(t, client, "u", `return describe()`).text; !strings.Contains(roots, `describe(\"admin\"): the panel's tools.`) || !strings.Contains(roots, `describe(\"blog\")`) {
		t.Fatalf("roots: %s", roots)
	}
	if tools := run(t, client, "u", `return describe("admin")`).text; !strings.Contains(tools, "siteSave(") {
		t.Fatalf("admin: %s", tools)
	}
}

// The API runs no panel gate; Panel.Admits in its middleware repeats one,
// as ExampleNewAPI shows.
func TestAnAPIRepeatsAPanelsGateInItsMiddleware(t *testing.T) {
	type userKey struct{}
	p := &admin.Panel{ID: "admin", Prefix: "/admin", Gates: []admin.PanelGate{func(_ *web.Request, user any) error {
		if user != "manager" {
			return &admin.HTTPError{Status: 403, Message: "Managers only."}
		}

		return nil
	}}}
	asPanel := mcp.MiddlewareFunc(func(c *mcp.Call, next mcp.Next) (any, error) {
		if err := p.Admits(c.Request, c.Request.Context().Value(userKey{})); err != nil {
			return nil, err
		}

		return next(c)
	})
	client := laraveltest.New(t, laravel.Options{Packages: []laravel.Package{
		mcp.NewAPI(mcp.APIConfig{
			Authenticate: func(r *web.Request) any { return r.Header.Get("X-User") },
			WithUser:     func(ctx context.Context, user any) context.Context { return context.WithValue(ctx, userKey{}, user) },
			Middleware:   []mcp.Middleware{asPanel},
			Ops:          blogOps(&[]int{}, &[]string{}),
		}),
	}})
	client.WithHeader("X-User", "manager").PostJSON("/api/blog/posts/publish", map[string]any{"id": 1}).AssertOK()
	client.WithHeader("X-User", "author").PostJSON("/api/blog/posts/publish", map[string]any{"id": 1}).AssertStatus(403)
}
