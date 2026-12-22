// Package panel is the demo's tbtop admin panel: the same pages as apps/demo,
// written against the Go port.
package panel

import (
	"context"
	"net/http"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/adminauth"
	"github.com/DiVotek/tbtop/packages/go/admin/mcp"
	"go.laravel.com/auth"
	"go.laravel.com/web"

	"app/models"
)

// Notifications is the bell's store, on Laravel's notifications table.
var Notifications = admin.SQLNotifications{}

// MediaLibrary configures the media library: the defaults (public disk, PHP's
// accept list and profiles, public-only URL import). Tests swap its Fetch.
var MediaLibrary = &admin.Media{}

// Admin is the demo panel served under /admin.
func Admin() *admin.Panel {
	p := &admin.Panel{
		ID:     "admin",
		Prefix: "/admin",
		Brand:  "Tabletop Go",
		// The demo builds the admin client from packages/client/src with Vite
		// (hot reload while the client changes). A host without a client of
		// its own leaves Client nil and gets the prebuilt one.
		Client: admin.HostClient(),
		User: func(r *web.Request) any {
			return models.CurrentUser(r.Context())
		},
		// Sign-in, password reset, profile, email verification and the
		// second factor (PHP's admin:install --2fa): the package's pages at
		// /admin/login, /admin/profile …, and LoginPath and Logout filled in.
		Packages:       []admin.Package{&adminauth.Auth[models.User]{TwoFactor: true}},
		Locales:        []string{"en", "uk"},
		Locale:         "en",
		ContentLocales: []string{"en", "uk"},
		Environment:    "local",
		Navigation:     admin.NavTopbar,
		NavigationGroups: []admin.NavGroup{
			{Key: "Overview", Icon: "home"},
			{Key: "Content", Icon: "file-text", Collapsible: true},
			{Key: "System", Icon: "settings", Collapsible: true, Collapsed: true,
				Sections: [][2]string{{"settings", "Settings"}, {"demos", "Demos"}}},
		},
		NavigationItems: []admin.NavLink{
			{Label: "Documentation", URL: "https://github.com/DiVotek/tbtop", Icon: "globe", Group: "Resources", NewTab: true},
		},
		UserMenuItems: []admin.NavLink{{Label: "API Tokens", URL: "/admin/api-tokens", Icon: "key"}},
		CommandPalette: admin.Palette{Commands: []admin.PaletteCommand{
			{Label: "Create post", Icon: "file-text", URL: "/admin/posts/new", Group: "Actions"},
			{Label: "tbtop on GitHub", Icon: "globe", URL: "https://github.com/DiVotek/tbtop", NewTab: true, Group: "Links"},
		}},
		Appearance: admin.Appearance{MaxContentWidth: admin.Size7xl},
		Chrome: &admin.Chrome{
			HeaderItems: func(s *admin.S, defaults []admin.Node) []admin.Node {
				return append(append([]admin.Node{s.Notifications()}, switchers(s)...), defaults...)
			},
			Footer: func(s *admin.S) admin.Node {
				return s.Row(s.DisplayText("Tabletop Go demo — shell authored by Panel.Chrome").Variant("muted"))
			},
		},
		Driver:        admin.SQLDriver{},
		HostRules:     admin.DatabaseHostRules(),
		Notifications: &admin.Notifications{Store: Notifications},
		// The media library at /admin/media-library and the media picker fields.
		// SVG uploads are cleaned by the built-in admin.SanitizeSVG.
		Media: MediaLibrary,
		Pages: []*admin.Page{
			dashboardPage(),
			postsPage(),
			postCreatePage(),
			postEditPage(),
			usersPage(),
			brandsPage(),
			dependentFieldsDemoPage(),
			liveRegionDemoPage(),
			relationDemoPage(),
			reorderablePostsPage(),
			validationRulesPage(),
			softDeletesPage(),
			settingsPage(),
			generalSettingsPage(),
			mailSettingsPage(),
			recordDetailPage(),
			postDocumentsPage(),
			centerLayoutPage(),
			newFieldsPage(),
			playgroundPage(),
			uploadDemoPage(),
			apiTokensPage(),
			admin.MediaLibraryPage(),
			mediaPage(),
			mediaNewPage(),
			mediaEditPage(),
		},
	}
	p.Middleware = []web.Middleware{shellSwitch{panel: p}}

	return p
}

// MCP is the panel's MCP server: agents reach it at POST /api/admin/mcp with a
// token from `go run . admin:mcp-token admin@admin.com`.
func MCP() mcp.Config {
	return mcp.Config{
		Authenticate: func(r *web.Request) any {
			return models.UserByToken(r.Context(), r.BearerToken())
		},
		WithUser: func(ctx context.Context, user any) context.Context {
			return auth.WithUser(ctx, user.(*models.User))
		},
		FetchRemote: func(ctx context.Context, url string) (*http.Response, error) { return FetchRemote(ctx, url) },
		// The experimental run tool: one script for many calls.
		Codemode: &mcp.Codemode{},
	}
}
