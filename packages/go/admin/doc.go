// Package admin is the Go port of tbtop/admin: admin pages written in a Go DSL
// serialize to the StructureNode JSON that the shared React client renders.
//
// Install it as a Laravel for Go package in bootstrap/app.go, with one or more
// panels, and the MCP server from package admin/mcp when agents should reach it:
//
//	panel := adminpanel.Panel()
//	Packages: []laravel.Package{
//		admin.New(panel),
//		mcp.New(panel, mcp.Config{Authenticate: tokenUser}),
//	},
//
// Each page is a named GET route ("admin.posts.edit"): ctx.URL("posts.edit", id)
// builds its path, and route:list shows it. Panel.Middleware and Page.Middleware
// wrap a page together with its endpoints (forms, tables, actions, uploads).
//
// The DSL mirrors the PHP and Node packages: fields and columns are named by
// strings, rules are Laravel rule strings, and every builder is fluent. A
// misuse of the DSL (an unknown option value, a duplicate name) panics while
// the page is built, the way regexp.MustCompile does: it is a bug in the page,
// and admintest.CheckPages, which builds every page of a panel, catches it.
package admin
