package admin_test

import (
	"testing"
	"time"

	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/inertia"
	"go.laravel.com/laraveltest"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/admintest"
)

func zonedPanel() *admin.Panel {
	return &admin.Panel{Prefix: "/admin", AllowGuests: true, Pages: []*admin.Page{{
		Path: "event", Title: "Event",
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Form("event", s.Datetime("at")).Record(map[string]any{"at": "2026-12-03 10:12:00"}), nil
		},
	}}}
}

// Without Panel.Timezone the panel reads APP_TIMEZONE, as Laravel's app.timezone.
func TestAPanelTakesTheAppTimezoneFromAPPTIMEZONE(t *testing.T) {
	client := laraveltest.New(t, laravel.Options{
		Packages:   []laravel.Package{admin.New(zonedPanel())},
		Middleware: func(m *laravel.Middleware, _ *config.Config) { m.Web.Append(inertia.Middleware{}) },
	}, laraveltest.Env(map[string]string{"SESSION_DRIVER": "memory", "INERTIA_SSR": "false", "APP_TIMEZONE": "Europe/Kyiv"}))

	admintest.New(t, client.Client, "/admin").Page("event").AssertFieldValue("at", "2026-12-03T08:12:00Z")
	admintest.New(t, install(t, zonedPanel()).Client, "/admin").Page("event").AssertFieldValue("at", "2026-12-03T10:12:00Z")

	explicit := zonedPanel()
	explicit.Timezone = time.FixedZone("UTC+5", 5*3600)
	client = laraveltest.New(t, laravel.Options{
		Packages:   []laravel.Package{admin.New(explicit)},
		Middleware: func(m *laravel.Middleware, _ *config.Config) { m.Web.Append(inertia.Middleware{}) },
	}, laraveltest.Env(map[string]string{"SESSION_DRIVER": "memory", "INERTIA_SSR": "false", "APP_TIMEZONE": "Europe/Kyiv"}))
	admintest.New(t, client.Client, "/admin").Page("event").AssertFieldValue("at", "2026-12-03T05:12:00Z")
}

// A zone name that isn't one stops the app at start.
func TestAnUnknownAPPTIMEZONEStopsTheStart(t *testing.T) {
	_, err := laravel.New(laravel.Options{
		Config:   laraveltest.Config(),
		Env:      config.NewEnv(map[string]string{"APP_TIMEZONE": "Mars/Base"}),
		Packages: []laravel.Package{admin.New(zonedPanel())},
	})
	if err == nil {
		t.Fatal("the app started with APP_TIMEZONE=Mars/Base")
	}
}
