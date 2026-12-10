package migrations

import (
	"context"

	"go.laravel.com/schema"
)

func createLocationsTables(ctx context.Context) error {
	err := schema.Create(ctx, "countries", func(table *schema.Blueprint) {
		table.ID()
		table.String("name")
		table.Timestamps()
	})
	if err != nil {
		return err
	}

	return schema.Create(ctx, "cities", func(table *schema.Blueprint) {
		table.ID()
		table.ForeignID("country_id").Constrained().CascadeOnDelete()
		table.String("name")
		table.Timestamps()
	})
}
