package routes

import (
	"net/http"

	"go.laravel.com/auth"
	"go.laravel.com/config"
	"go.laravel.com/routing"
	"go.laravel.com/web"

	"app/handlers/sessions"
	"app/panel"
)

func Web(route *routing.Router, cfg *config.Config) {
	route.Redirect("/", "/admin")

	route.Prefix("/admin").Middleware(auth.RedirectIfAuthenticated{}).Group(func(route *routing.Router) {
		route.Get("/login", sessions.Create).Name("login")
		route.Post("/login", sessions.Store)
	})

	// The panel owns every other /admin path: pages, its JSON endpoints and logout.
	panel.Admin().Routes(route)

	route.Fallback(func(*web.Request) *web.Response {
		return web.Abort(http.StatusNotFound)
	})
}
