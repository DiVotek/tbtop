use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("posts", |table| {
            table.integer("sort_order").default(0).index();
        })
        .await
}
