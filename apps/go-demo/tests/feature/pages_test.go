package feature_test

import (
	"strings"
	"testing"
)

// Every demo page renders for the admin, with no server error.
func TestEveryDemoPageRenders(t *testing.T) {
	client := signedIn(t)
	for _, path := range []string{
		"", "posts", "posts/new", "users", "brands", "reorderable-posts", "soft-deletes",
		"dependent-fields-demo", "live-region-demo", "relation-demo", "upload-demo",
		"validation-rules", "settings", "settings/general", "settings/mail", "api-tokens",
		"record-detail", "layout-preview/center",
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
