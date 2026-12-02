use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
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
