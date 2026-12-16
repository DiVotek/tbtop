package migrations

import (
	"context"

	"go.laravel.com/schema"
)

func createPostsTable(ctx context.Context) error {
	return schema.Create(ctx, "posts", func(table *schema.Blueprint) {
		table.ID()
		table.JSON("title")
		table.JSON("intro").Nullable()
		table.String("slug").Unique()
		table.JSON("body").Nullable()
		table.Boolean("published").Default(false)
		table.DateTime("published_at").Nullable()
		table.Integer("views").Unsigned().Default(0)
		table.Float("rating").Nullable()
		table.JSON("metadata").Default("{}")
		table.ForeignID("author_id").Nullable().References("users").NullOnDelete()
		table.JSON("sections").Nullable()
		table.String("cover_url").Nullable()
		table.String("color").Length(9).Nullable()
		table.Integer("sort_order").Unsigned().Default(0).Index()
		table.SoftDeletes()
		table.Timestamps()
	})
}
