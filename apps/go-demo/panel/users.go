package panel

import (
	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/db"

	"app/models"
)

func usersPage() *admin.Page {
	return &admin.Page{
		Path:  "users",
		Title: "Users",
		Nav:   &admin.NavEntry{Group: "Overview", Label: "Users", Icon: "users", Order: 1},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.TableFor[models.User]().Columns(
				admin.Col("name").Label("Name").Sortable().Searchable(),
				admin.Col("email").Label("Email").Searchable(),
				admin.Col("role").Label("Role").Enum[models.Role](),
				admin.Col("city.name").Label("City").Sortable().Searchable(),
			).Filters(s.Select("role").Label("Role").Enum[models.Role]()).
				DefaultSort("name", "asc"), nil
		},
	}
}

func brandsPage() *admin.Page {
	return &admin.Page{
		Path:  "brands",
		Title: "Brands",
		Nav:   &admin.NavEntry{Label: "Brands", Icon: "star", Group: "Content", Order: 3},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Table("brands").Source(admin.TableSource{Table: "brands"}).Columns(
				admin.Col("name").Label("Name").Translatable().Sortable().Searchable(),
				admin.Col("slug").Label("Slug"),
				admin.Col("website").Label("Website"),
			).Query(func(*admin.Ctx) (any, error) { return db.Table("brands"), nil }), nil
		},
	}
}
