package feature_test

import (
	"testing"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/model"
	"go.laravel.com/webtest"

	"app/models"
)

/* Restore and force delete act only on the table's scope, and force delete
only on trashed rows: a key from the request is never trusted on its own. */

func trashPost(t *testing.T, client *laraveltest.Client, id int64) {
	t.Helper()
	if _, err := db.Table("posts").WhereEq("id", id).Update(client.Context(), db.Values{"deleted_at": "2026-12-01 00:00:00"}); err != nil {
		t.Fatal(err)
	}
}

func postExists(t *testing.T, client *laraveltest.Client, id int64) bool {
	t.Helper()
	n, err := db.Table("posts").WhereEq("id", id).Count(client.Context())
	if err != nil {
		t.Fatal(err)
	}

	return n > 0
}

// ownPost is a post of the seeded non-admin, trashed or not.
func ownPost(t *testing.T, client *laraveltest.Client, slug string, trashed bool) int64 {
	t.Helper()
	user, err := model.Query[models.User]().WhereEq("role", "user").First(client.Context())
	if err != nil {
		t.Fatal(err)
	}
	values := db.Values{
		"title": `{"en":"Mine"}`, "slug": slug, "author_id": user.ID,
		"created_at": "2026-12-01 00:00:00", "updated_at": "2026-12-01 00:00:00",
	}
	if trashed {
		values["deleted_at"] = "2026-12-01 00:00:00"
	}
	id, err := db.Table("posts").InsertGetID(client.Context(), values)
	if err != nil {
		t.Fatal(err)
	}

	return id
}

func rowAction(client *laraveltest.Client, name string, id int64) *webtest.Response {
	return client.PostJSON("/admin/posts/actions/"+name, map[string]any{"payload": map[string]any{"row": map[string]any{"id": id}}})
}

func bulkAction(client *laraveltest.Client, name string, ids ...int64) *webtest.Response {
	selection := []any{}
	for _, id := range ids {
		selection = append(selection, id)
	}

	return client.PostJSON("/admin/posts/actions/"+name, map[string]any{"payload": map[string]any{
		"selection": selection, "bulk": map[string]any{"table": "posts"},
	}})
}

func TestRestoringAPostOutsideTheScopeIsNotFound(t *testing.T) {
	client := signedInAsUser(t)
	id := firstPostID(t, client, true)
	trashPost(t, client, id)

	rowAction(client, "restore", id).AssertNotFound()
	if deletedAt(t, client, id) == nil {
		t.Fatal("a post outside the scope was restored")
	}
}

func TestForceDeletingAPostOutsideTheScopeIsNotFound(t *testing.T) {
	client := signedInAsUser(t)
	trashed, active := firstPostID(t, client, true), firstPostID(t, client, false)
	trashPost(t, client, trashed)

	rowAction(client, "forceDelete", trashed).AssertNotFound()
	rowAction(client, "forceDelete", active).AssertNotFound()
	if !postExists(t, client, trashed) || !postExists(t, client, active) {
		t.Fatal("a post outside the scope was force-deleted")
	}
}

func TestABulkRestoreTouchesOnlyTheScope(t *testing.T) {
	client := signedInAsUser(t)
	theirs := firstPostID(t, client, true)
	trashPost(t, client, theirs)
	mine := ownPost(t, client, "mine-trashed", true)

	bulkAction(client, "restoreSelected", theirs, mine).AssertOK()
	if deletedAt(t, client, theirs) == nil {
		t.Fatal("a bulk restore restored a post outside the scope")
	}
	if deletedAt(t, client, mine) != nil {
		t.Fatal("a bulk restore skipped the user's own post")
	}
}

func TestABulkForceDeleteTouchesOnlyTheScope(t *testing.T) {
	client := signedInAsUser(t)
	trashed, active := firstPostID(t, client, true), firstPostID(t, client, false)
	trashPost(t, client, trashed)
	mine := ownPost(t, client, "mine-trashed", true)

	bulkAction(client, "forceDeleteSelected", trashed, active, mine).AssertOK()
	if !postExists(t, client, trashed) || !postExists(t, client, active) {
		t.Fatal("a bulk force delete removed a post outside the scope")
	}
	if postExists(t, client, mine) {
		t.Fatal("a bulk force delete skipped the user's own trashed post")
	}
}

func TestABulkActionWithoutItsTableTouchesNothing(t *testing.T) {
	client := signedInAsUser(t)
	id := firstPostID(t, client, true)
	trashPost(t, client, id)

	client.PostJSON("/admin/posts/actions/forceDeleteSelected", map[string]any{"payload": map[string]any{
		"selection": []any{id},
	}})
	if !postExists(t, client, id) {
		t.Fatal("a bulk force delete without its table removed a post")
	}
}

func TestForceDeleteLeavesActivePosts(t *testing.T) {
	client := signedIn(t)
	active, other := firstPostID(t, client, true), firstPostID(t, client, false)

	rowAction(client, "forceDelete", active).AssertNotFound()
	bulkAction(client, "forceDeleteSelected", other).AssertOK()
	if !postExists(t, client, active) || !postExists(t, client, other) {
		t.Fatal("force delete removed a post that was not in the trash")
	}
}

func TestTheAdminRestoresAndForceDeletesAnyTrashedPost(t *testing.T) {
	client := signedIn(t)
	restored, deleted := firstPostID(t, client, true), firstPostID(t, client, false)
	trashPost(t, client, restored)
	trashPost(t, client, deleted)

	rowAction(client, "restore", restored).AssertOK()
	if deletedAt(t, client, restored) != nil {
		t.Fatal("the admin could not restore a trashed post")
	}
	bulkAction(client, "forceDeleteSelected", deleted).AssertOK()
	if postExists(t, client, deleted) {
		t.Fatal("the admin could not force-delete a trashed post")
	}
	trashPost(t, client, restored)
	rowAction(client, "forceDelete", restored).AssertOK()
	if postExists(t, client, restored) {
		t.Fatal("the admin could not force-delete a trashed post by row")
	}
}

func TestTheEditPageOfAPostOutsideTheScopeIsNotFound(t *testing.T) {
	client := signedInAsUser(t)
	id := firstPostID(t, client, true)
	path := "/admin/posts/" + itoa(id) + "/edit"

	client.Get(path).AssertNotFound()
	client.From(path).PostJSON(path+"/forms/post", map[string]any{
		"title": map[string]any{"en": "Hijacked"}, "slug": "hijacked", "published": true,
		"views": 3, "published_at": "2026-01-02T10:00:00Z",
	}).AssertNotFound()
	client.AssertDatabaseMissing("posts", db.Values{"slug": "hijacked"})
}

func editAction(client *laraveltest.Client, id int64, name string) *webtest.Response {
	return client.PostJSON("/admin/posts/"+itoa(id)+"/edit/actions/"+name, map[string]any{"payload": map[string]any{}})
}

func TestATrashedPostIsRestoredAndForceDeletedFromItsPage(t *testing.T) {
	client := signedIn(t)
	restored, deleted := firstPostID(t, client, true), firstPostID(t, client, false)
	trashPost(t, client, restored)
	trashPost(t, client, deleted)

	editAction(client, restored, "restore").AssertOK().AssertJSONPath("effects.1.kind", "redirect")
	if deletedAt(t, client, restored) != nil {
		t.Fatal("the post page did not restore its post")
	}
	editAction(client, deleted, "forceDelete").AssertOK()
	if postExists(t, client, deleted) {
		t.Fatal("the post page did not force-delete its post")
	}
}

func TestALivePostHasNoRestoreOrForceDeleteOnItsPage(t *testing.T) {
	client := signedIn(t)
	id := firstPostID(t, client, true)

	editAction(client, id, "forceDelete").AssertNotFound()
	if !postExists(t, client, id) {
		t.Fatal("a live post was force-deleted from its page")
	}
}

func TestAPostPageOutsideTheScopeRestoresNothing(t *testing.T) {
	client := signedInAsUser(t)
	id := firstPostID(t, client, true)
	trashPost(t, client, id)

	editAction(client, id, "restore").AssertNotFound()
	editAction(client, id, "forceDelete").AssertNotFound()
	if !postExists(t, client, id) || deletedAt(t, client, id) == nil {
		t.Fatal("a post outside the scope was changed from its page")
	}
}
