package feature_test

import (
	"context"
	"strings"
	"sync/atomic"
	"testing"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/model"

	"app/bootstrap"
	"app/models"
	"app/tests"
)

// signedInAsUser is a seeded non-admin: the posts table's scope hides the
// admin's posts from them.
func signedInAsUser(t *testing.T) *laraveltest.Client {
	t.Helper()
	client := signedOut(t)
	user, err := model.Query[models.User]().WhereEq("role", "user").First(client.Context())
	if err != nil {
		t.Fatal(err)
	}

	return client.ActingAs(&user)
}

func deletedAt(t *testing.T, client *laraveltest.Client, id int64) any {
	t.Helper()
	value, err := db.Table("posts").WhereEq("id", id).Value[any](client.Context(), "deleted_at")
	if err != nil {
		t.Fatal(err)
	}

	return value
}

func TestTheScopeHidesRowsAndTabCounts(t *testing.T) {
	signedInAsUser(t).GetJSON("/admin/posts/tables/posts").AssertOK().
		AssertJSONPath("data.total", 0).
		AssertJSONPath("data.tabCounts.published", 0)
}

func TestARowActionOutsideTheScopeIsNotFound(t *testing.T) {
	client := signedInAsUser(t)
	id := firstPostID(t, client, true)
	client.PostJSON("/admin/posts/actions/delete", map[string]any{"payload": map[string]any{"row": map[string]any{"id": id}}}).
		AssertNotFound()
	if deletedAt(t, client, id) != nil {
		t.Fatal("a post outside the scope was deleted")
	}
}

func TestACellOutsideTheScopeIsNotFound(t *testing.T) {
	client := signedInAsUser(t)
	id := firstPostID(t, client, false)
	client.PostJSON("/admin/posts/cells/posts/published", map[string]any{"payload": map[string]any{"id": id, "value": true}}).
		AssertNotFound()
}

func TestAModalOutsideTheScopeIsNotFound(t *testing.T) {
	client := signedInAsUser(t)
	id := firstPostID(t, client, true)
	client.PostJSON("/admin/posts/actions/view/data", map[string]any{"payload": map[string]any{"row": map[string]any{"id": id}}}).
		AssertNotFound()
}

func TestAModalLoadsTheRecordInsideTheScope(t *testing.T) {
	client := signedIn(t)
	id := firstPostID(t, client, true)
	client.PostJSON("/admin/posts/actions/view/data", map[string]any{"payload": map[string]any{"row": map[string]any{"id": id}}}).
		AssertOK().
		AssertJSONPath("data.slug", "hello-tabletop")
}

func TestABulkSelectionOutsideTheScopeTouchesNothing(t *testing.T) {
	client := signedInAsUser(t)
	id := firstPostID(t, client, true)
	client.PostJSON("/admin/posts/actions/delete-selected", map[string]any{"payload": map[string]any{
		"selection": []any{id}, "bulk": map[string]any{"table": "posts"},
	}}).AssertOK()
	if deletedAt(t, client, id) != nil {
		t.Fatal("a bulk action deleted a post outside the scope")
	}
}

func TestABulkActionOnEveryMatchingRowFollowsTheTablesState(t *testing.T) {
	client := signedIn(t)
	published, draft := firstPostID(t, client, true), firstPostID(t, client, false)
	client.PostJSON("/admin/posts/actions/delete-selected", map[string]any{"payload": map[string]any{
		"selection": []any{}, "bulk": map[string]any{"table": "posts", "all": true, "query": "tab=published"},
	}}).AssertOK()
	if deletedAt(t, client, published) == nil {
		t.Fatal("a published post survived deleting every published post")
	}
	if deletedAt(t, client, draft) != nil {
		t.Fatal("a draft was deleted by an action on the published tab")
	}
}

func TestATypedRowActionGetsTheRecord(t *testing.T) {
	client := signedIn(t)
	id := firstPostID(t, client, true)
	client.PostJSON("/admin/posts/actions/delete", map[string]any{"payload": map[string]any{"row": map[string]any{"id": id}}}).
		AssertOK()
	if deletedAt(t, client, id) == nil {
		t.Fatal("the row action did not delete its record")
	}
}

func TestATypedCellDecodesItsValue(t *testing.T) {
	client := signedIn(t)
	id := firstPostID(t, client, false)
	client.PostJSON("/admin/posts/cells/posts/published", map[string]any{"payload": map[string]any{"id": id, "value": "nope"}}).
		AssertUnprocessable()
	client.PostJSON("/admin/posts/cells/posts/published", map[string]any{"payload": map[string]any{"id": id, "value": true}}).
		AssertOK()
	client.AssertDatabaseHas("posts", db.Values{"id": id, "published": true})
}

// One page costs the same queries whatever its row count: relations and
// typed records load per page, never per row.
func TestATablePageQueryCountDoesNotGrowWithRows(t *testing.T) {
	var queries atomic.Int64
	options := bootstrap.Options()
	options.QueryListener = func(_ context.Context, q db.ExecutedQuery) {
		if strings.HasPrefix(strings.ToLower(q.SQL), "select") {
			queries.Add(1)
		}
	}
	counted := laraveltest.New(t, options, tests.Defaults()...)
	counted.Seed("database")
	admin := seededAdmin(t, counted)
	counted = counted.ActingAs(&admin)

	page := func() int64 {
		queries.Store(0)
		counted.GetJSON("/admin/posts/tables/posts").AssertOK()

		return queries.Load()
	}
	few := page()
	for i := range 12 {
		err := db.Table("posts").Insert(counted.Context(), db.Values{
			"title": `{"en":"Extra"}`, "slug": "extra-" + itoa(int64(i)), "author_id": admin.ID,
			"created_at": "2026-12-01 00:00:00", "updated_at": "2026-12-01 00:00:00",
		})
		if err != nil {
			t.Fatal(err)
		}
	}
	if many := page(); many != few {
		t.Fatalf("a page with more rows ran %d queries, %d with fewer", many, few)
	}
}
