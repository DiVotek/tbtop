package migrations

import (
	"context"

	"go.laravel.com/schema"
)

// createMediaTable is the demo's own uploads table (Media pages), apart from the
// package's media library tables (admin.MediaMigration).
func createMediaTable(ctx context.Context) error {
	return schema.Create(ctx, "media", func(table *schema.Blueprint) {
		table.ID()
		table.String("path")
		table.String("filename")
		table.String("url")
		table.String("mime_type").Length(100)
		table.BigInteger("filesize").Unsigned()
		table.Integer("width").Unsigned().Nullable()
		table.Integer("height").Unsigned().Nullable()
		table.String("alt").Nullable()
		table.Timestamps()
	})
}

func addCoverMediaIDToPostsTable(ctx context.Context) error {
	return schema.Alter(ctx, "posts", func(table *schema.Blueprint) {
		table.BigInteger("cover_media_id").Unsigned().Nullable()
	})
}
