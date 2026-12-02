use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("settings", |table| {
            table.id();
            table.string("site_name").default("Tabletop Demo");
            table.string("tagline").nullable();
            table.boolean("maintenance_mode").default(false);
            table.integer("max_upload_mb").default(10);
            table.date("launch_date").nullable();
            table.timestamps();
        })
        .await
}
