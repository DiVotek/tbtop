use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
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
