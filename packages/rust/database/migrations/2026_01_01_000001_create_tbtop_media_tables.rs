//! `tbtop_media_folders` and `tbtop_media`: the media library, in the shape PHP tbtop/admin's
//! migrations leave them, so a database the PHP panel shares keeps its media: a deleted
//! folder's items and subfolders fall back to the root (`nullOnDelete`). Skipped when the
//! tables are already there.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("tbtop_media_folders").await? {
        tx.schema()
            .create("tbtop_media_folders", |t| {
                t.id();
                t.string("name");
                t.foreign_id("parent_id")
                    .nullable()
                    .references("tbtop_media_folders")
                    .null_on_delete();
                t.timestamps();
            })
            .await?;
    }
    if tx.schema().has_table("tbtop_media").await? {
        return Ok(());
    }
    tx.schema()
        .create("tbtop_media", |t| {
            t.id();
            t.foreign_id("folder_id")
                .nullable()
                .references("tbtop_media_folders")
                .null_on_delete();
            t.string("name");
            t.string("disk");
            t.string("path");
            t.string("mime").length(100);
            t.big_integer("size").unsigned();
            t.integer("width").unsigned().nullable();
            t.integer("height").unsigned().nullable();
            t.json("sizes").nullable();
            t.string("alt").nullable();
            t.text("description").nullable();
            t.json("tags").nullable();
            t.timestamps();
        })
        .await
}
