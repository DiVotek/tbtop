// Package admin is the demo's tbtop admin panel: the same pages as apps/demo,
// written against the Go port.
package admin

import (
	tbtop "github.com/DiVotek/tbtop/packages/go"
	"go.laravel.com/auth"
	"go.laravel.com/web"

	"app/models"
)

// Panel is the demo panel served under /admin.
func Panel() *tbtop.Panel {
	return &tbtop.Panel{
		ID:        "admin",
		Prefix:    "/admin",
		Brand:     "Tabletop Go",
		LoginPath: "/admin/login",
		User: func(r *web.Request) any {
			return models.CurrentUser(r.Context())
		},
		Logout:         auth.Logout,
		ContentLocales: []string{"en", "uk"},
		Driver:         tbtop.SQLDriver{},
		HostRules:      tbtop.DatabaseHostRules(),
		Pages: []*tbtop.Page{
			dashboardPage(),
			postsPage(),
			postCreatePage(),
			postEditPage(),
			usersPage(),
			brandsPage(),
		},
	}
}
