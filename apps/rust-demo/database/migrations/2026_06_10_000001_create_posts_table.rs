use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("posts", |table| {
            table.id();
            table.string("title");
            table.string("intro").nullable();
            table.string("slug").unique();
            table.json("body").nullable();
            table.string("status").default("draft");
            table.boolean("published").default(false);
            table.date("published_at").nullable();
            table.integer("views").default(0);
            table.foreign_id("author_id").nullable().references("users").null_on_delete();
            table.json("sections").nullable();
            table.timestamps();
        })
        .await
}
