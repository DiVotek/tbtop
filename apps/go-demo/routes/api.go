package routes

import (
	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/routing"
	"go.laravel.com/web"

	"app/panel"
)

func API(route *routing.Router, cfg *config.Config) {
	route.Get("/version", version)

	// The panel's MCP server: token auth, no session or CSRF.
	panel.Admin().MCPRoutes(route)
}

func version(*web.Request) *web.Response {
	return web.JSON(map[string]string{"laravel": laravel.Version})
}
