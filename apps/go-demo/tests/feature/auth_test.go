package feature_test

import (
	"testing"

	"go.laravel.com/laraveltest"
	"go.laravel.com/model"

	"app/models"
	"app/tests"
)

func TestGuestsAreSentToTheLoginPage(t *testing.T) {
	client := tests.New(t)

	client.Get("/admin").AssertRedirect("/admin/login")
	client.Get("/admin/login").
		AssertOK().
		AssertInertia("admin/page").
		AssertProp("layout", "center").
		AssertProp("title", "Sign in")
}

func TestTheSeededAdminSignsIn(t *testing.T) {
	client := tests.New(t)
	client.Seed("database")

	admin := seededAdmin(t, client)

	client.From("/admin/login").
		PostJSON("/admin/login/forms/login", map[string]any{"email": "admin@admin.com", "password": "password"}).
		AssertRedirect("/admin").
		AssertAuthenticatedAs(&admin)
}

func TestAWrongPasswordIsRejected(t *testing.T) {
	client := tests.New(t)
	client.Seed("database")

	client.From("/admin/login").
		PostJSON("/admin/login/forms/login", map[string]any{"email": "admin@admin.com", "password": "wrong"}).
		AssertRedirectBackWithErrors("email").
		AssertGuest()
}

func TestAGuestSignsInBackToThePageTheyOpened(t *testing.T) {
	client := tests.New(t)
	client.Seed("database")

	client.Get("/admin/posts").AssertRedirect("/admin/login")
	client.From("/admin/login").
		PostJSON("/admin/login/forms/login", map[string]any{"email": "admin@admin.com", "password": "password"}).
		AssertRedirect("/admin/posts")
}

func TestASignedInAdminSkipsTheLoginPage(t *testing.T) {
	client := tests.New(t)
	client.Seed("database")

	admin := seededAdmin(t, client)

	client.ActingAs(&admin).Get("/admin/login").AssertRedirect("/admin")
}

func TestTheSignedInAdminSeesTheDashboard(t *testing.T) {
	client := tests.New(t)
	client.Seed("database")

	admin := seededAdmin(t, client)

	client.ActingAs(&admin).Get("/admin").
		AssertOK().
		AssertInertia("admin/page").
		AssertProp("title", "Dashboard").
		AssertProp("tbtop.user.email", "admin@admin.com")
}

func TestLogoutSignsOut(t *testing.T) {
	client := tests.New(t)
	client.Seed("database")

	admin := seededAdmin(t, client)

	client.ActingAs(&admin).Post("/admin/logout", nil).AssertRedirect("/admin/login").AssertGuest()
}

func seededAdmin(t *testing.T, client *laraveltest.Client) models.User {
	t.Helper()

	admin, err := model.Query[models.User]().WhereEq("email", "admin@admin.com").First(client.Context())
	if err != nil {
		t.Fatal(err)
	}

	return admin
}
