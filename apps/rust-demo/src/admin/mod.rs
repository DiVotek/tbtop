//! The admin panel (as `apps/demo/app/Admin`): its pages, data backends and appearance.

pub mod input;
pub mod pages;
pub mod vite;

use std::sync::Arc;

use tbtop_admin::prelude::*;
use tbtop_admin::server::SqlDriver;

use crate::models::User;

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
        .mcp(mcp())
}

/// The panel's MCP server at `POST /api/admin/mcp`: an agent sending
/// `Authorization: Bearer $MCP_TOKEN` acts as `admin@admin.com`, with exactly that user's
/// permissions. Without `MCP_TOKEN` nobody gets in. Upload fields take `{url}`, fetched
/// from public addresses only. `run` (experimental codemode) takes a script of many calls.
fn mcp() -> McpConfig {
    McpConfig::new(|request: McpRequest| async move {
        let expected = std::env::var("MCP_TOKEN").unwrap_or_default();
        let sent = request.bearer_token().unwrap_or_default();
        if expected.is_empty() || !same_secret(sent, &expected) {
            return Ok(None);
        }
        let admin = User::query()
            .filter(User::email.eq("admin@admin.com"))
            .first()
            .await?;
        Ok(admin.map(|u| AuthUser::new(u.id.to_string(), &u.name, &u.email)))
    })
    .fetch_remote(PublicOnlyFetch::new())
    .codemode(Codemode::new())
}

/// Compares a sent secret with the expected one in time that does not depend on where they
/// differ (only on the length).
fn same_secret(sent: &str, expected: &str) -> bool {
    sent.len() == expected.len()
        && sent
            .bytes()
            .zip(expected.bytes())
            .fold(0u8, |diff, (a, b)| diff | (a ^ b))
            == 0
}
