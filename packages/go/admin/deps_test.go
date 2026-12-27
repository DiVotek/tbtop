package admin_test

import (
	"reflect"
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin"
)

// A dependsOn parent that holds a list (multiple select, tags) used to reach the
// closures as nothing: the dependent stayed unfiltered. Closures take the parents
// as admin.Deps or as the plain map they always took.
func TestDependencyValuesKeepListsAndRanges(t *testing.T) {
	deps := admin.DependencyValues([]string{"tags", "period", "name", "none", "empty"}, map[string]any{
		"tags":   []any{"1", 2, "", nil, map[string]any{"deep": "x"}},
		"period": map[string]any{"from": "2026-01-01", "to": "2026-01-31"},
		"name":   "Ann",
		"empty":  []any{},
	})
	if got := deps.List("tags"); !reflect.DeepEqual(got, []string{"1", "2"}) {
		t.Fatalf("List(tags) = %v", got)
	}
	if from, to := deps.Range("period"); from != "2026-01-01" || to != "2026-01-31" {
		t.Fatalf("Range(period) = %q, %q", from, to)
	}
	if deps.String("name") != "Ann" || !reflect.DeepEqual(deps.List("name"), []string{"Ann"}) {
		t.Fatalf("name = %q / %v", deps.String("name"), deps.List("name"))
	}
	if deps.Has("none") || deps.Has("empty") || len(deps) != 3 {
		t.Fatalf("deps = %v, want tags, period and name only", deps)
	}
	var plain map[string]string = deps
	if admin.Deps(plain).List("tags")[1] != "2" {
		t.Fatalf("a plain map reads the list through admin.Deps")
	}
}

func TestClosuresTakeDepsOrThePlainMap(t *testing.T) {
	seen := map[string]any{}
	panel := &admin.Panel{Prefix: "/admin", AllowGuests: true, Pages: []*admin.Page{{
		Path: "books", Title: "Books",
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Form("book",
				s.Select("tags").Multiple().Options(admin.Choice{Value: "1", Label: "One"}, admin.Choice{Value: "2", Label: "Two"}),
				s.Select("author").DependsOn("tags").Search(func(_ *admin.Ctx, l admin.Lookup) ([]admin.Choice, error) {
					seen["search"] = l.Deps.List("tags")
					return nil, nil
				}).Creatable([]admin.Field{s.Text("name")}, func(_ *admin.Ctx, v map[string]any, deps admin.Deps) (admin.Choice, error) {
					seen["create"] = deps.List("tags")
					return admin.Choice{Value: "9", Label: "x"}, nil
				}),
				s.Select("old").Creatable([]admin.Field{s.Text("name")}, func(_ *admin.Ctx, _ map[string]any) (admin.Choice, error) {
					return admin.Choice{Value: "1", Label: "x"}, nil
				}),
				s.Daterange("stay").DependsOn("tags").DisabledRanges(func(_ *admin.Ctx, deps map[string]string) ([]admin.DayRange, error) {
					seen["ranges"] = admin.Deps(deps).List("tags")
					return nil, nil
				}),
				s.LiveRegion("summary").DependsOn("tags").Render(func(_ *admin.Ctx, deps admin.Deps, s *admin.S) ([]admin.Node, error) {
					seen["region"] = deps.List("tags")
					return nil, nil
				}),
			), nil
		},
	}}}
	client := install(t, panel)
	body := map[string]any{"deps": map[string]any{"tags": []any{"1", "2"}}}

	client.PostJSON("/admin/books/select-options/author", map[string]any{"search": "", "deps": body["deps"]}).AssertOK()
	client.PostJSON("/admin/books/select-create/author", map[string]any{"name": "New", "deps": body["deps"]}).AssertOK()
	client.PostJSON("/admin/books/select-create/old", map[string]any{"name": "New"}).AssertOK()
	client.PostJSON("/admin/books/daterange-ranges/stay", body).AssertOK()
	client.PostJSON("/admin/books/live-region/summary", body).AssertOK()

	want := []string{"1", "2"}
	for _, key := range []string{"search", "create", "ranges", "region"} {
		if !reflect.DeepEqual(seen[key], want) {
			t.Errorf("%s saw %v, want %v", key, seen[key], want)
		}
	}
}
