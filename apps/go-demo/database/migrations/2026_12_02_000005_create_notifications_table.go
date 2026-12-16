package migrations

import (
	"context"

	"go.laravel.com/schema"
)

// createNotificationsTable is Laravel's notifications table: the admin bell's store.
func createNotificationsTable(ctx context.Context) error {
	return schema.Create(ctx, "notifications", func(table *schema.Blueprint) {
		table.UUID("id").Primary()
		table.String("type")
		table.Morphs("notifiable")
		table.Text("data")
		table.Timestamp("read_at").Nullable()
		table.Timestamps()
	})
}
