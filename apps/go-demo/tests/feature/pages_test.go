package feature_test

import (
	"strings"
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin/admintest"
)

// Every demo page renders for the admin, with no server error.
func TestEveryDemoPageRenders(t *testing.T) {
	client := signedIn(t)
	for _, path := range []string{
		"", "posts", "posts/new", "users", "brands", "reorderable-posts", "soft-deletes",
		"dependent-fields-demo", "live-region-demo", "relation-demo", "upload-demo",
		"validation-rules", "settings", "settings/general", "settings/mail", "api-tokens",
		"record-detail", "layout-preview/center", "new-features", "playground",
	} {
		t.Run(path, func(t *testing.T) {
			client.Get("/admin/" + path).AssertOK().AssertInertia("admin/page")
		})
	}
}

func TestThePostDocumentsPageRendersForAPost(t *testing.T) {
	client := signedIn(t)
	client.Get("/admin/posts/" + itoa(firstPostID(t, client, true)) + "/documents").AssertOK().AssertProp("title", "Post documents")
	client.Get("/admin/posts/999999/documents").AssertNotFound()
}

func TestTheMailSettingsNeverSendTheStoredSecret(t *testing.T) {
	res := signedIn(t).Get("/admin/settings/mail").AssertOK()
	if strings.Contains(res.Body, "re_demo_8f2a91c4") {
		t.Fatal("the API key reached the browser")
	}
	if !strings.Contains(res.Body, "…91c4") {
		t.Fatal("the API key preview is missing")
	}
}

func TestPlaygroundActionsAndFormsRoundTrip(t *testing.T) {
	panel, _ := panelFor(t)
	page := panel.Page("playground").AssertOK()

	page.CallAction("ping", admintest.Call{}).AssertHasNoErrors().AssertNotified("Pong")
	page.Form("contact").Fill(admintest.Bag{"phone": "(555) 123-4567"}).Submit().AssertNotified("Phone saved: (555) 123-4567")
	page.Form("contact").Fill(admintest.Bag{"phone": "555"}).Submit().AssertHasErrors("phone")
}

func TestTheNewFieldKindsEchoTheirValues(t *testing.T) {
	panel, _ := panelFor(t)

	panel.Page("new-features").Form("newFields").Submit().
		AssertNotified("channels=[email] plan=pro tags=[new] volume=40")
}

func TestTheDashboardWidgetsAnswer(t *testing.T) {
	client := signedIn(t)

	client.GetJSON("/admin/data/byInterval?interval=day").AssertOK()
	client.GetJSON("/admin/data/byStatus").AssertOK()
	client.GetJSON("/admin/tables/latestPosts").AssertOK().AssertJSONPath("data.perPage", float64(5))

	panel, _ := panelFor(t)
	panel.Page("").CallAction("send-test-notification", admintest.Call{}).AssertNotified("Test notification sent")
}
