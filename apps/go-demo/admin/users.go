package admin

import (
	tbtop "github.com/DiVotek/tbtop/packages/go"
	"go.laravel.com/db"
)

func usersPage() *tbtop.Page {
	return &tbtop.Page{
		Path:  "users",
		Title: "Users",
		Nav:   &tbtop.NavEntry{Label: "Users", Icon: "users", Order: 3},
		View: func(s *tbtop.S, _ *tbtop.PageCtx) (any, error) {
			return s.Table("users").Source(tbtop.TableSource{Table: "users"}).Columns(
				tbtop.Col("name").Label("Name").Sortable().Searchable(),
				tbtop.Col("email").Label("Email").Searchable(),
				tbtop.Col("role").Label("Role").Badge(tbtop.Badges{
					"admin": {Label: "Admin", Color: "primary"}, "user": {Label: "User", Color: "gray"},
				}),
				tbtop.Col("city").Label("City").Sortable().Searchable().
					Related(tbtop.RelatedColumn{Relation: "city", Table: "cities", Column: "name", ForeignKey: "city_id"}),
			).DefaultSort("name", "asc").
				Query(func(*tbtop.Ctx) (any, error) { return db.Table("users"), nil }), nil
		},
	}
}

func brandsPage() *tbtop.Page {
	return &tbtop.Page{
		Path:  "brands",
		Title: "Brands",
		Nav:   &tbtop.NavEntry{Label: "Brands", Icon: "tag", Group: "Content", Order: 4},
		View: func(s *tbtop.S, _ *tbtop.PageCtx) (any, error) {
			return s.Table("brands").Source(tbtop.TableSource{Table: "brands"}).Columns(
				tbtop.Col("name").Label("Name").Translatable().Sortable().Searchable(),
				tbtop.Col("slug").Label("Slug"),
				tbtop.Col("website").Label("Website"),
			).Query(func(*tbtop.Ctx) (any, error) { return db.Table("brands"), nil }), nil
		},
	}
}
