use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("cities", |table| {
            table.id();
            table.foreign_id("country_id").constrained().cascade_on_delete();
            table.string("name");
            table.timestamps();
            table.unique(["country_id", "name"]);
        })
        .await
}
