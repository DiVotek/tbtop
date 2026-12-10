package migrations

import (
	"context"

	"go.laravel.com/schema"
)

func createBrandsAndSettingsTables(ctx context.Context) error {
	err := schema.Create(ctx, "brands", func(table *schema.Blueprint) {
		table.ID()
		table.JSON("name")
		table.String("slug").Unique()
		table.String("website").Nullable()
		table.Timestamps()
	})
	if err != nil {
		return err
	}

	return schema.Create(ctx, "settings", func(table *schema.Blueprint) {
		table.ID()
		table.String("site_name").Default("Tabletop Demo")
		table.String("tagline").Nullable()
		table.Boolean("maintenance_mode").Default(false)
		table.Integer("max_upload_mb").Unsigned().Default(10)
		table.DateTime("launch_date").Nullable()
		table.JSON("theme").Default(`{"primary":"#3b82f6","accent":"#f59e0b"}`)
		table.Timestamps()
	})
}
