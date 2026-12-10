package feature_test

import (
	"strconv"
	"testing"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/webtest"

	"app/tests"
)

func signedIn(t *testing.T) *laraveltest.Client {
	t.Helper()
	client := tests.New(t)
	client.Seed("database")
	admin := seededAdmin(t, client)
	return client.ActingAs(&admin)
}

func signedOut(t *testing.T) *laraveltest.Client {
	t.Helper()
	client := tests.New(t)
	client.Seed("database")

	return client
}

func TestGuestsCannotReachPanelPages(t *testing.T) {
	client := tests.New(t)

	client.Get("/admin/posts").AssertRedirect("/admin/login")
	client.GetJSON("/admin/posts/tables/posts").AssertUnauthorized()
}

func TestThePostsPageRendersItsTable(t *testing.T) {
	signedIn(t).Get("/admin/posts").
		AssertOK().
		AssertInertia("admin/page").
		AssertProp("title", "Posts").
		AssertProp("breadcrumbs.0.label", "Content").
		AssertProp("breadcrumbs.0.url", "/admin/brands")
}

// The dashboard's path is "", which must not make it every root page's parent.
func TestTheSidebarListsEveryRootPage(t *testing.T) {
	signedIn(t).Get("/admin/posts").AssertInertiaMatches(func(props *webtest.JSON) {
		props.Count("tbtop.nav", 4)
		props.Count("tbtop.nav.0.items", 2)
		props.Count("tbtop.nav.1.items", 7)
		props.Where("tbtop.nav.0.items.0.href", func(href string) bool { return href == "/admin" })
		props.Etc()
	})
}

func TestTheTableEndpointProjectsOnlyVisibleColumns(t *testing.T) {
	signedIn(t).GetJSON("/admin/posts/tables/posts?sort=views&dir=desc").
		AssertOK().
		AssertJSONMatches(func(j *webtest.JSON) {
			j.Has("data.total")
			j.First("data.data", func(row *webtest.JSON) {
				row.Has("id")
				row.Has("title")
				row.Missing("slug")
				row.Missing("body")
				row.Missing("metadata")
				row.Etc()
			})
			j.Etc()
		})
}

// A dotted relation column ships under its flat key, as PHP sends it.
func TestARelationColumnShipsUnderItsDottedKey(t *testing.T) {
	type page struct {
		Data struct {
			Data []map[string]any `json:"data"`
		} `json:"data"`
	}
	body := signedIn(t).GetJSON("/admin/posts/tables/posts").AssertOK().JSON[page]()
	if len(body.Data.Data) == 0 || body.Data.Data[0]["author.name"] != "Admin" {
		t.Fatalf("want author.name = Admin on the first row, got %v", body.Data.Data)
	}
}

func TestAnUnknownSortFallsBackToTheDefault(t *testing.T) {
	signedIn(t).GetJSON("/admin/posts/tables/posts?sort=password&dir=asc").AssertOK()
}

func TestTheRelatedColumnSearchesTheRelatedTable(t *testing.T) {
	signedIn(t).GetJSON("/admin/users/tables/users?search=Kyiv").
		AssertOK().
		AssertJSONMatches(func(j *webtest.JSON) {
			j.Count("data.data", 2)
			j.Etc()
		})
}

func TestAnInlineToggleSavesAndRefreshesTheTable(t *testing.T) {
	client := signedIn(t)
	id := firstPostID(t, client, false)

	client.PostJSON("/admin/posts/cells/posts/published", map[string]any{"payload": map[string]any{"id": id, "value": true}}).
		AssertOK().
		AssertJSONPath("effects.0.kind", "refreshTable")
	client.AssertDatabaseHas("posts", db.Values{"id": id, "published": true})
}

func TestTheEditFormSavesAndRejectsADuplicateSlug(t *testing.T) {
	client := signedIn(t)
	id := firstPostID(t, client, true)
	path := "/admin/posts/" + itoa(id) + "/edit"

	client.Get(path).AssertOK().AssertProp("title", "Edit post")

	body := map[string]any{
		"title": map[string]any{"en": "Renamed"}, "slug": "renamed-post", "published": true,
		"views": 3, "published_at": "2026-01-02T10:00:00Z",
	}
	client.From(path).PostJSON(path+"/forms/post", body).AssertRedirectBackWithoutErrors()
	client.AssertDatabaseHas("posts", db.Values{"id": id, "slug": "renamed-post"})

	body["slug"] = "server-driven-forms"
	client.From(path).PostJSON(path+"/forms/post", body).AssertRedirectBackWithErrors("slug")
}

func firstPostID(t *testing.T, client *laraveltest.Client, published bool) int64 {
	t.Helper()
	id, err := db.Table("posts").WhereEq("published", published).OrderBy("id").Value[int64](client.Context(), "id")
	if err != nil {
		t.Fatal(err)
	}

	return id
}

func itoa(n int64) string { return strconv.FormatInt(n, 10) }

// A search term's % and _ are literal, as in the PHP ContainsMatch: "%" alone
// must not match every row, on own columns and through a related column.
func TestSearchWildcardsAreLiteral(t *testing.T) {
	client := signedIn(t)
	for _, path := range []string{
		"/admin/posts/tables/posts?search=%25",
		"/admin/posts/tables/posts?search=_",
		"/admin/users/tables/users?search=%25",
		"/admin/users/tables/users?search=_",
	} {
		client.GetJSON(path).AssertOK().AssertJSONMatches(func(j *webtest.JSON) {
			j.Count("data.data", 0)
			j.Etc()
		})
	}
	client.GetJSON("/admin/users/tables/users?search=kyiv").AssertOK().AssertJSONMatches(func(j *webtest.JSON) {
		j.Count("data.data", 2)
		j.Etc()
	})
}
