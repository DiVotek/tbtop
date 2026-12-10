package migrations

import (
	"context"

	"go.laravel.com/schema"
)

func addRoleAndCityToUsersTable(ctx context.Context) error {
	return schema.Alter(ctx, "users", func(table *schema.Blueprint) {
		table.String("role").Default("admin")
		table.ForeignID("city_id").Nullable().Constrained().NullOnDelete()
	})
}
