package feature_test

import (
	"testing"

	"go.laravel.com/db"
	"go.laravel.com/webtest"
)

func TestTheBellListsTheSeededWelcome(t *testing.T) {
	client := signedIn(t)

	client.Get("/admin/posts").AssertProp("tbtop.notifications.pollInterval", 30000)
	client.GetJSON("/admin/api/notifications").AssertOK().AssertJSONMatches(func(j *webtest.JSON) {
		j.Equals("unreadCount", 1)
		j.Count("data", 1)
		j.First("data", func(n *webtest.JSON) {
			n.Equals("title", "Welcome to the Go demo")
			n.Equals("color", "success")
			n.Equals("actions.0.url", "/admin/posts")
			n.Equals("readAt", nil)
			n.Etc()
		})
	})
}

func TestTheBellMarksReadAndDeletes(t *testing.T) {
	client := signedIn(t)
	id, err := db.Table("notifications").Value[string](client.Context(), "id")
	if err != nil {
		t.Fatal(err)
	}

	client.PostJSON("/admin/api/notifications/"+id+"/read", nil).AssertNoContent()
	client.GetJSON("/admin/api/notifications").AssertJSONPath("unreadCount", 0)
	client.PostJSON("/admin/api/notifications/missing/read", nil).AssertNotFound()
	client.DeleteJSON("/admin/api/notifications/" + id).AssertNoContent()
	client.AssertDatabaseCount("notifications", 0)
}

func TestGuestsGetNoNotifications(t *testing.T) {
	tests := signedOut(t)

	tests.GetJSON("/admin/api/notifications").AssertUnauthorized()
}
