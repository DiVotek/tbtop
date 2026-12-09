use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("brands", |table| {
            table.id();
            table.string("name");
            table.string("slug").unique();
            table.string("website").nullable();
            table.timestamps();
        })
        .await
}
