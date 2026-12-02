//! The admin panel (as `apps/demo/app/Admin`): its pages, data backends and appearance.

pub mod input;
pub mod pages;
pub mod vite;

use std::sync::Arc;

use tbtop_admin::prelude::*;
use tbtop_admin::server::{SqlDriver, SqlSource};

use crate::models::{Brand, Post};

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
        .head_html(vite::head());

    // The package ships no database-backed notification store yet: the bell is in-memory.
    let notifications = Arc::new(InMemoryNotificationStore::new());
    TabletopAdmin::new(config)
        .driver(Arc::new(driver()))
        .disk(Arc::new(StorageDisk::public()))
        .notifications(notifications.clone())
        .pages(pages::all(notifications))
}

/// The table sources: models, with soft-deleted posts left out and users without secrets.
fn driver() -> SqlDriver {
    SqlDriver::new()
        .source(
            "posts",
            SqlSource::model::<Post>().scope(Post::deleted_at.is_null()),
        )
        .model::<Brand>()
        .source(
            "users",
            SqlSource::table("users").columns(["id", "name", "email", "role", "created_at"]),
        )
}
