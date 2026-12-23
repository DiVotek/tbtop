package mcp_test

import (
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin/mcp"
	"go.laravel.com/db"
	"go.laravel.com/web"
)

func requestAs(user string) *web.Request {
	r := httptest.NewRequest("POST", "/", nil)
	r.Header.Set("X-User", user)

	return web.NewRequest(r)
}

func registryOf(t *testing.T, declare func(o *mcp.Ops), middleware ...mcp.Middleware) *mcp.Registry {
	t.Helper()
	reg, err := mcp.NewRegistry(declare, middleware...)
	if err != nil {
		t.Fatal(err)
	}

	return reg
}

func TestGoCodeCallsAnOperationBehindItsMiddleware(t *testing.T) {
	published, calls, outer := []int{}, []string{}, []string{}
	reg := registryOf(t, blogOps(&published, &calls), mcp.MiddlewareFunc(func(c *mcp.Call, next mcp.Next) (any, error) {
		outer = append(outer, c.Path)

		return next(c)
	}))
	if _, err := reg.Call(requestAs("intern"), "blog.posts.publish", map[string]any{"id": 1}); err == nil || !strings.Contains(err.Error(), "Editors only.") {
		t.Fatalf("an intern's call answered %v", err)
	}
	if len(published) != 0 {
		t.Fatalf("an intern published %v", published)
	}
	// A form sends its keys as text.
	if _, err := reg.Call(requestAs("editor"), "blog.posts.publish", map[string]any{"id": "7"}); err != nil {
		t.Fatal(err)
	}
	if toJSON(published) != `[7]` || len(calls) != 2 || len(outer) != 2 {
		t.Fatalf("published %v, the group's middleware saw %v, the registry's %v", published, calls, outer)
	}
}

func TestATotalCountsEveryMatchOfTheFilterOnce(t *testing.T) {
	client := blogClient(t, &[]int{})
	type countedPosts struct {
		mcp.List
		mcp.Counted
	}
	reg := registryOf(t, func(o *mcp.Ops) {
		o.Prefix("posts").Read("list", "List posts.", func(_ *web.Request, in countedPosts) (mcp.Page[post], error) {
			q, err := postFields.Apply(db.Table("posts"), in.List, "posts.id")
			if err != nil {
				return mcp.Page[post]{}, err
			}
			var rows []post
			if err := q.GetInto(client.Context(), &rows); err != nil {
				return mcp.Page[post]{}, err
			}
			page := mcp.PageOf(rows, in.List)
			if !in.Total {
				return page, nil
			}
			matches, err := postFields.Filter(db.Table("posts"), in.Where)
			if err != nil {
				return page, err
			}
			n, err := matches.Count(client.Context())

			return page.WithTotal(int(n)), err
		}).WithFields(postFields)
	})
	// Posts 1 and 3 match, and post 3 through both of its tags.
	args := map[string]any{"limit": 1, "fields": []any{"id"}, "where": map[string]any{"field": "tags.name", "op": "in", "value": []any{"wool", "winter"}}}
	for _, want := range []string{`{"items":[{"id":1}],"more":true}`, `{"items":[{"id":1}],"more":true,"total":2}`} {
		got, err := reg.Call(requestAs("editor"), "posts.list", args)
		if err != nil || toJSON(got) != want {
			t.Fatalf("got %s, %v; want %s", toJSON(got), err, want)
		}
		args["total"] = true
	}
}

func TestAnUpdateKeepsWhatIsLeftOutAndClearsWhatIsNull(t *testing.T) {
	type update struct {
		Title mcp.Optional[*string] `json:"title,omitzero"`
		Views mcp.Optional[int]     `json:"views,omitzero"`
	}
	type row struct {
		Title *string `json:"title"`
		Views int     `json:"views"`
	}
	reg := registryOf(t, func(o *mcp.Ops) {
		o.Prefix("posts").Write("update", "Change a post.", func(_ *web.Request, in update) (row, error) {
			title := "Wool socks"
			stored := row{Title: &title, Views: 10}
			in.Title.Into(&stored.Title)
			in.Views.Into(&stored.Views)

			return stored, nil
		})
	})
	for _, c := range []struct {
		args map[string]any
		want string
	}{
		{map[string]any{}, `{"title":"Wool socks","views":10}`},
		{map[string]any{"views": 0}, `{"title":"Wool socks","views":0}`},
		{map[string]any{"title": nil}, `{"title":null,"views":10}`},
		{map[string]any{"views": nil}, `posts.update: null is not a number: leave the key out to keep the stored value (it takes: title, views).`},
		{map[string]any{"title": "42", "views": "42"}, `{"title":"42","views":42}`},
	} {
		got, err := reg.Call(requestAs("editor"), "posts.update", c.args)
		if err != nil {
			got = err.Error()
		}
		if s, ok := got.(string); ok && s == c.want {
			continue
		}
		if toJSON(got) != c.want {
			t.Errorf("%v: got %s, %v; want %s", c.args, toJSON(got), err, c.want)
		}
	}
}

func TestOnlyAnOperationThatCountsOffersTotal(t *testing.T) {
	type counted struct {
		mcp.List
		mcp.Counted
	}
	reg := registryOf(t, func(o *mcp.Ops) {
		o.Prefix("posts").Read("list", "List posts.", func(_ *web.Request, in listPosts) (mcp.Page[int], error) {
			return mcp.PageOf([]int{1}, in.List), nil
		})
		o.Prefix("posts").Read("count", "Count posts.", func(_ *web.Request, in counted) (mcp.Page[int], error) {
			return mcp.PageOf([]int{1}, in.List).WithTotal(1), nil
		})
	})
	if _, err := reg.Call(requestAs("editor"), "posts.list", map[string]any{"total": true}); err == nil || !strings.Contains(err.Error(), `takes no key "total"`) {
		t.Fatalf("a list that does not count answered total with %v", err)
	}
	described, err := reg.Describe(requestAs("editor"), "posts.list", "posts.count")
	if err != nil {
		t.Fatal(err)
	}
	if strings.Count(described, "total?: boolean") != 1 {
		t.Fatalf("total is offered by other than the counting list:\n%s", described)
	}
}
