//! The media tables' migrations come only with a panel on `SqlMediaLibrary`.
#![cfg(feature = "database-sqlite")]

use std::sync::Arc;

use laravel::testing::MakesConsoleRequests;
use tbtop_admin::server::SqlMediaLibrary;
use tbtop_admin::{PanelConfig, TabletopAdmin, TabletopServiceProvider};

async fn has_media_table(admin: TabletopAdmin) -> bool {
    let app = laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("DB_MAX_CONNECTIONS", "1"),
        ])
        .with_providers(move |providers| {
            providers.add(TabletopServiceProvider::new(admin));
        })
        .refresh_database()
        .create();
    app.scope(async || {
        laravel::db::default_connection()
            .expect("default connection")
            .schema()
            .has_table("tbtop_media")
            .await
            .expect("inspect tables")
    })
    .await
}

#[tokio::test]
async fn a_panel_without_the_sql_library_adds_no_media_tables() {
    let admin = TabletopAdmin::new(PanelConfig::new("admin", "/admin"));
    assert!(!has_media_table(admin).await);
}

#[tokio::test]
async fn a_panel_on_the_sql_library_migrates_the_media_tables() {
    let admin = TabletopAdmin::new(PanelConfig::new("admin", "/admin"))
        .media(Arc::new(SqlMediaLibrary::new()));
    assert!(has_media_table(admin).await);
}

#[tokio::test]
async fn the_regenerate_command_runs_on_the_panel_library() {
    let admin = TabletopAdmin::new(PanelConfig::new("admin", "/admin"))
        .media(Arc::new(SqlMediaLibrary::new()));
    let app = laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("DB_MAX_CONNECTIONS", "1"),
        ])
        .with_providers(move |providers| {
            providers.add(TabletopServiceProvider::new(admin));
        })
        .refresh_database()
        .create();

    app.command("tbtop:media-regenerate --force")
        .await
        .assert_successful()
        .assert_error_output_contains("Wrote 0 variant(s) for 0 media item(s).");
    app.command("tbtop:media-regenerate --profile thumb --profile nope")
        .await
        .assert_failed()
        .assert_error_output_contains("Unknown profile(s): nope.");
}
