package dashboard

import (
	"go.laravel.com/inertia"
	"go.laravel.com/model"
	"go.laravel.com/web"

	"app/models"
)

func Show(r *web.Request) *web.Response {
	posts, err := model.Query[models.Post]().WhereNull("deleted_at").Count(r)
	if err != nil {
		return web.Fail(err)
	}

	return inertia.Render("Dashboard", inertia.Props{
		"user":  models.CurrentUser(r),
		"posts": posts,
	})
}
