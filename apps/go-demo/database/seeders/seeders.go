package seeders

import (
	"context"
	tbtop "github.com/DiVotek/tbtop/packages/go/admin"
	"strings"
	"time"

	laravel "go.laravel.com"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/hash"
	"go.laravel.com/model"

	"app/models"
	"app/panel"
)

var All = []laravel.Seeder{
	{Name: "database", Run: database},
}

func database(ctx context.Context) error {
	password, err := hash.Make(ctx, "password")
	if err != nil {
		return err
	}

	admin, _, err := model.UpdateOrCreate[models.User](ctx,
		db.Values{"email": "admin@admin.com"},
		db.Values{"name": "Admin", "password": password, "role": "admin", "email_verified_at": date.Now(ctx)},
	)
	if err != nil {
		return err
	}

	for _, post := range posts(date.Now(ctx), admin.ID) {
		if _, _, err := model.UpdateOrCreate[models.Post](ctx, db.Values{"slug": post["slug"]}, post); err != nil {
			return err
		}
	}

	for _, brand := range brands() {
		if _, _, err := model.UpdateOrCreate[models.Brand](ctx, db.Values{"slug": brand["slug"]}, brand); err != nil {
			return err
		}
	}

	if err := seedLocations(ctx, password); err != nil {
		return err
	}

	if _, err = models.CurrentSetting(ctx); err != nil {
		return err
	}

	return seedNotifications(ctx, admin)
}

type location struct {
	country string
	cities  []city
}

type city struct {
	name   string
	people []string
}

var locations = []location{
	{"Ukraine", []city{{"Kyiv", []string{"Olena Koval", "Dmytro Savchenko"}}, {"Lviv", []string{"Sofia Melnyk", "Andrii Boyko"}}}},
	{"Poland", []city{{"Warsaw", []string{"Jan Kowalski", "Anna Wojcik"}}, {"Krakow", []string{"Piotr Lewandowski"}}}},
	{"Germany", []city{{"Berlin", []string{"Lukas Becker", "Mia Schmidt"}}, {"Munich", []string{"Leon Fischer"}}}},
}

func seedLocations(ctx context.Context, password string) error {
	for _, loc := range locations {
		country, _, err := model.UpdateOrCreate[models.Country](ctx, db.Values{"name": loc.country}, nil)
		if err != nil {
			return err
		}

		for _, c := range loc.cities {
			city, _, err := model.UpdateOrCreate[models.City](ctx, db.Values{"country_id": country.ID, "name": c.name}, nil)
			if err != nil {
				return err
			}

			for _, person := range c.people {
				_, _, err := model.UpdateOrCreate[models.User](ctx,
					db.Values{"email": slug(person) + "@demo.test"},
					db.Values{"name": person, "password": password, "role": "user", "city_id": city.ID, "email_verified_at": date.Now(ctx)},
				)
				if err != nil {
					return err
				}
			}
		}
	}

	return nil
}

func brands() []db.Values {
	return []db.Values{
		{"name": translations("en", "Brand", "uk", "Марка"), "slug": "brand", "website": "https://example.com"},
		{"name": translations("en", "Acme", "uk", "Акме"), "slug": "acme", "website": nil},
		{"name": translations("uk", "Тільки укр"), "slug": "uk-only", "website": nil},
	}
}

func posts(now time.Time, authorID int64) []db.Values {
	monthsAgo := func(n int) time.Time { return now.AddDate(0, -n, 0) }

	return []db.Values{
		{
			"title":        translations("en", "Hello Tabletop"),
			"slug":         "hello-tabletop",
			"intro":        translations("en", "First post", "uk", "Перший допис"),
			"published":    true,
			"published_at": monthsAgo(5),
			"views":        320,
			"rating":       4.5,
			"author_id":    authorID,
			"cover_url":    "https://picsum.photos/seed/hello-tabletop/80",
			"color":        "#2563eb",
			"sections":     db.NewJSON([]models.Section{{Heading: "Welcome", Body: "Welcome to the demo."}}),
			"created_at":   monthsAgo(5),
		},
		{
			"title":        translations("en", "Designing the admin DSL"),
			"slug":         "designing-the-admin-dsl",
			"intro":        translations("en", "How the structure DSL works", "uk", "Як працює DSL структури"),
			"body":         db.NewJSON(map[string]any{"en": bodyWithEmbeds(), "uk": nil}),
			"published":    true,
			"published_at": monthsAgo(4),
			"views":        210,
			"rating":       4.0,
			"author_id":    authorID,
			"cover_url":    "https://picsum.photos/seed/designing-the-admin-dsl/80",
			"color":        "#16a34a",
			"created_at":   monthsAgo(4),
		},
		{
			"title":        translations("en", "Server-driven forms"),
			"slug":         "server-driven-forms",
			"published":    true,
			"published_at": monthsAgo(4).AddDate(0, 0, 10),
			"views":        95,
			"author_id":    authorID,
			"created_at":   monthsAgo(4).AddDate(0, 0, 10),
		},
		{
			"title":      translations("en", "Charts and dashboards"),
			"slug":       "charts-and-dashboards",
			"published":  false,
			"views":      12,
			"rating":     3.5,
			"author_id":  authorID,
			"created_at": monthsAgo(3),
		},
		{
			"title":        translations("en", "Table actions in depth"),
			"slug":         "table-actions-in-depth",
			"published":    true,
			"published_at": monthsAgo(2),
			"views":        540,
			"rating":       4.8,
			"author_id":    authorID,
			"cover_url":    "https://picsum.photos/seed/table-actions/80",
			"color":        "#f59e0b",
			"sections": db.NewJSON([]models.Section{
				{Heading: "Row actions", Body: "Edit and delete."},
				{Heading: "Bulk actions", Body: "Selection-driven."},
			}),
			"created_at": monthsAgo(2),
		},
		{
			"title":      translations("en", "Validation round-trips"),
			"slug":       "validation-round-trips",
			"published":  false,
			"views":      7,
			"author_id":  authorID,
			"created_at": monthsAgo(2).AddDate(0, 0, 12),
		},
		{
			"title":        translations("en", "Inertia under the hood"),
			"slug":         "inertia-under-the-hood",
			"published":    true,
			"published_at": monthsAgo(1),
			"views":        130,
			"rating":       4.2,
			"author_id":    authorID,
			"created_at":   monthsAgo(1),
		},
		{
			"title":      translations("en", "Roadmap: relations and uploads"),
			"slug":       "roadmap-relations-and-uploads",
			"intro":      translations("en", "What lands next", "uk", "Що буде далі"),
			"published":  false,
			"views":      41,
			"author_id":  authorID,
			"created_at": now.AddDate(0, 0, -6),
		},
	}
}

func translations(pairs ...string) db.JSON[models.Translations] {
	values := models.Translations{}
	for i := 0; i+1 < len(pairs); i += 2 {
		values[pairs[i]] = pairs[i+1]
	}

	return db.NewJSON(values)
}

func slug(name string) string {
	return strings.ReplaceAll(strings.ToLower(name), " ", "-")
}

func bodyWithEmbeds() map[string]any {
	paragraph := func(text string) map[string]any {
		return map[string]any{
			"type": "paragraph", "version": 1, "direction": nil, "format": "", "indent": 0,
			"children": []any{map[string]any{
				"type": "text", "version": 1, "text": text, "detail": 0, "format": 0, "mode": "normal", "style": "",
			}},
		}
	}
	embed := func(id, kind string, data map[string]any) map[string]any {
		return map[string]any{"type": "embed", "version": 1, "id": id, "kind": kind, "data": data}
	}

	return map[string]any{"root": map[string]any{
		"type": "root", "version": 1, "direction": nil, "format": "", "indent": 0,
		"children": []any{
			paragraph("Blocks sit between paragraphs."),
			embed("3f6c0f7e-8d2a-4c1b-9e5f-1a2b3c4d5e6f", "callout", map[string]any{"title": "Heads up", "text": "Click the card to edit it."}),
			embed("9b1d2c3e-4f5a-4b6c-8d7e-0f1a2b3c4d5e", "legacy", map[string]any{"note": "kept as-is"}),
			paragraph("The legacy block above is not declared by this field."),
		},
	}}
}

// seedNotifications gives the admin a welcome in the header bell, once.
func seedNotifications(ctx context.Context, admin models.User) error {
	count, err := db.Table("notifications").WhereEq("notifiable_id", admin.ID).Count(ctx)
	if err != nil || count > 0 {
		return err
	}

	return tbtop.NewNotification("Welcome to the Go demo").
		Body("Every page here is served by the Go port of tbtop admin.").
		Success().Link("Open posts", "/admin/posts").
		SendTo(ctx, panel.Notifications, &admin)
}
