package panel

import (
	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/db"
)

func dashboardPage() *admin.Page {
	return &admin.Page{
		Path:  "",
		Title: "Dashboard",
		Nav:   &admin.NavEntry{Group: "Overview", Label: "Dashboard", Icon: "home"},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Stack(statsRow(s), latestPosts(s), notifyDemo(s), chartsGrid(s), displayShowcase(s)), nil
		},
	}
}

func posts() *db.Query { return db.Table("posts").WhereNull("deleted_at") }

func statsRow(s *admin.S) admin.Node {
	return s.Grid(admin.Cols(4),
		s.Stat("Total Posts").Value(count(posts())).Description("All time").Icon("file-text").Color(admin.ColorPrimary),
		s.Stat("Published").Value(count(posts().WhereEq("published", true))).Description("Live posts").Icon("globe").Color(admin.ColorSuccess),
		s.Stat("Drafts").Value(count(posts().WhereEq("published", false))).Description("Unpublished").Icon("pencil").Color(admin.ColorWarning),
		s.Stat("Recent posts").
			Params(s.Select("months").Options(choices("1", "Last month", "6", "Last 6 months", "12", "Last year")...).
				Default("6").Rules("in:1,6,12")).
			Value(admin.StatValue(func(ctx *admin.Ctx, params map[string]any) (any, error) {
				return posts().WhereRaw("created_at >= date('now', ?)", "-"+admin.ToString(params["months"])+" months").Count(ctx)
			})).
			Description("Posts created recently").Icon("clock").Color(admin.ColorInfo),
	)
}

func latestPosts(s *admin.S) admin.Node {
	return s.Stack(
		s.DisplayText("Latest posts").Variant("heading"),
		s.DisplayText("Refreshes every 10 seconds: a post created in another tab shows up here on its own.").Variant("muted"),
		// status is computed from published: Source.Columns keeps it out of the SELECT.
		s.Table("latestPosts").Source(admin.TableSource{Table: "posts", Columns: []string{"id", "title", "published", "created_at"}}).
			Selects("published").Columns(
			admin.Col("title").Label("Title").Translatable(),
			admin.Col("status").Label("Status").
				FormatUsing(func(_ any, row admin.Row) any {
					if truthy(row["published"]) {
						return "published"
					}

					return "draft"
				}).
				Badge(admin.Badges{"published": {Label: "Live", Color: "success"}, "draft": {Label: "Draft", Color: "gray"}}),
			admin.Col("created_at").Label("Created").Datetime(),
		).Query(func(*admin.Ctx) (any, error) { return posts().OrderByDesc("id"), nil }).
			Paginate(5, 5).Embedded().Poll(10),
	)
}

func truthy(v any) bool {
	switch t := v.(type) {
	case bool:
		return t
	case int64:
		return t != 0
	case float64:
		return t != 0
	case string:
		return t != "" && t != "0"
	}

	return false
}

func notifyDemo(s *admin.S) admin.Node {
	return s.Stack(
		s.DisplayText("Notifications").Variant("heading"),
		s.DisplayText("Send yourself a database notification, then watch the header bell pick it up on its next poll.").Variant("muted"),
		s.Action("send-test-notification").Label("Send test notification").Icon("star").
			Handle(func(ctx *admin.ActionCtx) (admin.Outcome, error) {
				err := admin.NewNotification("Welcome to the admin").
					Body("This is a database notification, delivered through the header bell.").
					Success().Link("Open dashboard", "/admin").
					SendTo(ctx, Notifications, ctx.User)
				if err != nil {
					return nil, err
				}

				return admin.NewEffects().Notify("Test notification sent"), nil
			}),
	)
}

func chartsGrid(s *admin.S) admin.Node {
	return s.Grid(admin.Cols(2),
		s.Chart("byInterval", "bar").Set("title", "Posts over time").XKey("period").
			Series(map[string]any{"dataKey": "count", "label": "Posts"}).
			Params(s.Select("interval").Options(choices("day", "Day", "week", "Week", "month", "Month")...).Default("month")).
			Query(func(ctx *admin.Ctx, params map[string]any) ([]map[string]any, error) {
				format := map[string]string{"day": "%Y-%m-%d", "week": "%Y-W%W"}[admin.ToString(params["interval"])]
				if format == "" {
					format = "%Y-%m"
				}
				type bucket struct {
					Period string `db:"period"`
					Count  int64  `db:"count"`
				}
				rows, err := posts().SelectRaw("strftime(?, created_at) as period, count(*) as count", format).
					GroupBy("period").OrderBy("period").Get[bucket](ctx)
				out := make([]map[string]any, len(rows))
				for i, row := range rows {
					out[i] = map[string]any{"period": row.Period, "count": row.Count}
				}

				return out, err
			}),
		s.Chart("byStatus", "donut").Set("title", "Published vs draft").NameKey("status").
			Series(map[string]any{"dataKey": "total", "label": "Posts"}).
			Query(func(ctx *admin.Ctx, _ map[string]any) ([]map[string]any, error) {
				type slice struct {
					Status string `db:"status"`
					Total  int64  `db:"total"`
				}
				rows, err := posts().SelectRaw("case when published = 1 then 'Published' else 'Draft' end as status, count(*) as total").
					GroupBy("published").OrderBy("total").Get[slice](ctx)
				out := make([]map[string]any, len(rows))
				for i, row := range rows {
					out[i] = map[string]any{"status": row.Status, "total": row.Total}
				}

				return out, err
			}),
	)
}

func displayShowcase(s *admin.S) admin.Node {
	return s.Stack(
		s.DisplayDivider(),
		s.DisplayText("Display Blocks").Variant("heading"),
		s.DisplayText("A compact tour of every display primitive.").Variant("muted"),
		s.DisplayText("Body text renders at the default size.").Variant("body"),
		s.DisplayAlert("This is an informational notice.").Title("Info").Color(admin.ColorInfo),
		s.DisplayAlert("Post published successfully.").Title("Success").Color(admin.ColorSuccess),
		s.DisplayAlert("Draft quota is almost full.").Title("Warning").Color(admin.ColorWarning),
		s.DisplayDivider(),
		s.DisplayHtml("<p><strong>HTML</strong> block: sanitized server-side, <em>safe markup</em> only. Chain .Trusted() for author-owned HTML.</p>"),
	)
}

func count(query *db.Query) admin.StatValue {
	return func(ctx *admin.Ctx, _ map[string]any) (any, error) { return query.Count(ctx) }
}
