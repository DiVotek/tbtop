// Package panel is the demo's tbtop admin panel: the same pages as apps/demo,
// written against the Go port.
package panel

import (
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
		Pages: []*admin.Page{
			dashboardPage(),
			postsPage(),
			postCreatePage(),
			postEditPage(),
			usersPage(),
			brandsPage(),
		},
	}
}
