// Package panel is the demo's tbtop admin panel: the same pages as apps/demo,
// written against the Go port.
package panel

import (
	"context"
	"net/http"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/auth"
	"go.laravel.com/web"

	"app/models"
)

// Notifications is the bell's store, on Laravel's notifications table.
var Notifications = admin.SQLNotifications{}

// Admin is the demo panel served under /admin.
func Admin() *admin.Panel {
	return &admin.Panel{
		ID:        "admin",
		Prefix:    "/admin",
		Brand:     "Tabletop Go",
		LoginPath: "/admin/login",
		User: func(r *web.Request) any {
			return models.CurrentUser(r.Context())
		},
		Logout:         auth.Logout,
		ContentLocales: []string{"en", "uk"},
		Driver:         admin.SQLDriver{},
		HostRules:      admin.DatabaseHostRules(),
		Notifications:  &admin.Notifications{Store: Notifications},
		// Agents reach the panel over MCP at POST /api/admin/mcp with a token
		// from `go run . admin:mcp-token admin@admin.com`.
		MCP: &admin.MCP{
			Authenticate: func(r *web.Request) any {
				return models.UserByToken(r.Context(), r.BearerToken())
			},
			FetchRemote: func(ctx context.Context, url string) (*http.Response, error) { return FetchRemote(ctx, url) },
		},
		Pages: []*admin.Page{
			dashboardPage(),
			postsPage(),
			postCreatePage(),
			postEditPage(),
			usersPage(),
			brandsPage(),
			uploadDemoPage(),
		},
	}
}
