package admin

import (
	tbtop "github.com/DiVotek/tbtop/packages/go"
	"go.laravel.com/db"
)

func dashboardPage() *tbtop.Page {
	return &tbtop.Page{
		Path:  "",
		Title: "Dashboard",
		Nav:   &tbtop.NavEntry{Label: "Dashboard", Icon: "layout-dashboard", Order: 1},
		View: func(s *tbtop.S, _ *tbtop.PageCtx) (any, error) {
			return s.Stack(
				s.Grid(tbtop.Breakpoints{SM: 1, MD: 3},
					s.Stat("Posts").Icon("file-text").Value(count(db.Table("posts").WhereNull("deleted_at"))),
					s.Stat("Published").Icon("check").Value(count(db.Table("posts").WhereNull("deleted_at").WhereEq("published", true))),
					s.Stat("Users").Icon("users").Value(count(db.Table("users"))),
				),
				s.Chart("viewsByPost", "bar").XKey("slug").
					Series(map[string]any{"dataKey": "views", "label": "Views"}).
					Query(func(ctx *tbtop.Ctx, _ map[string]any) ([]map[string]any, error) {
						rows, err := db.Table("posts").Select("slug", "views").WhereNull("deleted_at").
							OrderByDesc("views").Limit(8).Get[viewRow](ctx)
						if err != nil {
							return nil, err
						}
						out := make([]map[string]any, len(rows))
						for i, row := range rows {
							out[i] = map[string]any{"slug": row.Slug, "views": row.Views}
						}

						return out, nil
					}),
			), nil
		},
	}
}

type viewRow struct {
	Slug  string `db:"slug"`
	Views int64  `db:"views"`
}

func count(query *db.Query) tbtop.StatValue {
	return func(ctx *tbtop.Ctx, _ map[string]any) (any, error) { return query.Count(ctx) }
}
