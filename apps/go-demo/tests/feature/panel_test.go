package feature_test

import (
	"fmt"
	"testing"
	"time"

	"go.laravel.com/db"

	"github.com/DiVotek/tbtop/packages/go/admin/admintest"

	"app/panel"
)

func panelFor(t *testing.T) (*admintest.Panel, func(published bool) int64) {
	t.Helper()
	client := signedIn(t)

	return admintest.New(t, client.Client, "/admin"), func(published bool) int64 { return firstPostID(t, client, published) }
}

func TestThePostFormValidatesThroughTheTester(t *testing.T) {
	panel, postID := panelFor(t)
	id := postID(true)

	page := panel.Page("posts/{post}/edit", admintest.Params{"post": id}).AssertOK().AssertTitle("Edit post")
	page.AssertFieldVisible("slug").AssertFieldValue("title.en", "Hello Tabletop")

	page.Form("post").Fill(admintest.Bag{"slug": "server-driven-forms"}).Submit().
		AssertHasErrors("slug").AssertError("slug", "The Slug has already been taken.")
	page.Form().Fill(admintest.Bag{"title.en": ""}).Submit().AssertError("title.en", "required")
	page.Form().Fill(admintest.Bag{"slug": "hello-again"}).Submit().
		AssertHasNoErrors().AssertNotified("Post saved.")
}

func TestCreatingAPostRedirectsToItsEditPage(t *testing.T) {
	panel, _ := panelFor(t)

	result := panel.Page("posts/new").AssertOK().Form("post").
		Fill(admintest.Bag{"title": admintest.Bag{"en": "Fresh"}, "slug": "fresh-post"}).Submit()

	result.AssertHasNoErrors().AssertRedirect()
}

func TestThePostsTableThroughTheTester(t *testing.T) {
	panel, postID := panelFor(t)
	published, draft := postID(true), postID(false)
	table := panel.Page("posts").AssertOK().Table("posts")

	table.AssertColumnVisible("author.name").AssertColumnHidden("slug")
	table.Fetch().AssertCanSeeRecords(published, draft).AssertCell(published, "author.name", "Admin")
	table.Tab("published").Fetch().AssertCanSeeRecords(published).AssertCanNotSeeRecords(draft)
	table.Search("Hello").Fetch().AssertCountRecords(1)
	table.Sort("views", "desc").Search("").Tab("active").Fetch().AssertTabCount("published", 5)
}

func TestRowAndBulkDeletesAreSoftAndRestorable(t *testing.T) {
	panel, postID := panelFor(t)
	id := postID(true)
	table := panel.Page("posts").Table("posts")

	table.CallRowAction("delete", id).AssertHasNoErrors().AssertTableRefreshed()
	table.Fetch().AssertCanNotSeeRecords(id)
	table.Tab("trashed").Fetch().AssertCanSeeRecords(id)
	table.CallRowAction("restore", id).AssertHasNoErrors()
	table.Tab("active").Fetch().AssertCanSeeRecords(id)

	table.CallBulkAction("delete-selected", []any{id}).AssertHasNoErrors()
	table.Fetch().AssertCanNotSeeRecords(id)
}

func TestAnInlineCellSavesThroughTheTester(t *testing.T) {
	client := signedIn(t)
	panel := admintest.New(t, client.Client, "/admin")
	id := firstPostID(t, client, false)

	panel.Page("posts").Table().SetCell(id, "published", true).AssertTableRefreshed("posts")
	client.AssertDatabaseHas("posts", db.Values{"id": id, "published": true})
}

// Every page of the panel renders and every table on it loads, so a DSL
// mistake in any View fails here rather than on someone's first visit.
func TestEveryPageOfThePanelRenders(t *testing.T) {
	client := signedIn(t)
	tester := admintest.New(t, client.Client, "/admin")
	id := firstPostID(t, client, true)
	media, err := db.Table("media").InsertGetID(client.Context(), db.Values{
		"path": "uploads/a.png", "filename": "a.png", "url": "/storage/uploads/a.png", "mime_type": "image/png", "filesize": 1,
		"created_at": time.Now(), "updated_at": time.Now(),
	})
	if err != nil {
		t.Fatal(err)
	}

	tester.CheckPages(panel.Admin(), map[string]admintest.Params{
		"posts/{post}/edit":      {"post": id},
		"posts/{post}/documents": {"post": id},
		"media/{media}/edit":     {"media": media},
	})
}

// The demo's switchers keep a visitor's style preset and layout for the session.
func TestTheStyleAndLayoutPicksStickForTheSession(t *testing.T) {
	tester, _ := panelFor(t)
	shell := func(path string) string {
		page := tester.Page(path).AssertOK()
		props, _ := page.Response().JSON.(map[string]any)["props"].(map[string]any)
		tbtop, _ := props["tbtop"].(map[string]any)
		appearance, _ := tbtop["appearance"].(map[string]any)

		return fmt.Sprint(appearance["stylePreset"], " ", tbtop["navigation"])
	}

	for _, path := range []string{"posts?style=mira&nav=rail-sidebar", "users", "users?style=nope"} {
		if got := shell(path); got != "mira rail-sidebar" {
			t.Fatalf("%s: got %q, want the session's pick", path, got)
		}
	}
}
