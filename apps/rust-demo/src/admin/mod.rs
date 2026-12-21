//! The admin panel (as `apps/demo/app/Admin`): its pages, data backends and appearance.

pub mod input;
pub mod pages;
pub mod vite;

use std::sync::Arc;

use tbtop_admin::prelude::*;
use tbtop_admin::server::SqlDriver;

/// The `/admin` panel. Tables read the database through `SqlDriver`; uploads go to the
/// `public` storage disk.
pub fn panel() -> TabletopAdmin {
    let config = PanelConfig::new("admin", "/admin")
        .brand_name("tbtop · rust")
        .style_preset(StylePreset::Vega)
        .max_content_width(MaxWidth::Xl7)
        .environment_indicator("Rust Demo", Color::Success)
        .require_auth("/admin/login")
        .user_menu_items([UserMenuItem::new("Profile", "/admin/profile").icon("user")])
        .locales(["en", "uk"])
        // The demo builds the client from packages/client/src with Vite (hot reload while it
        // changes). A host without a client of its own leaves this out and gets the embedded one.
        .host_client()
        .head_html(vite::head());

    // The package ships no database-backed notification store yet: the bell is in-memory.
    let notifications = Arc::new(InMemoryNotificationStore::new());
    TabletopAdmin::new(config)
        // One driver for every table: each table names its model (`s.table_for::<Post>()`).
        .driver(Arc::new(SqlDriver::new()))
        .disk(Arc::new(StorageDisk::public()))
        .notifications(notifications.clone())
        .pages(pages::all(notifications))
}
