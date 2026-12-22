//! A panel's pages and configuration: the [`Page`] trait, [`PanelConfig`] and its parts,
//! notifications, upload storage and the client bundle's tags.

use std::any::Any;
use std::fmt::Display;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Map, Value};

use crate::dsl::{Node, RenderContext, S};
use crate::error::AdminError;

use super::page_url::PageUrlError;

mod client;
mod config;
mod notifications;
mod storage;
mod vite;

pub use client::PanelClient;
pub(crate) use client::{
    NAMESPACE as CLIENT_NAMESPACE, bundle as client_bundle, head_tags as client_head_tags,
};
pub use config::{
    Appearance, Brand, Chrome, DefaultChrome, EnvironmentIndicator, NavBadge, NavItem, PanelConfig,
    UserMenuItem,
};
pub use notifications::{InMemoryNotificationStore, Notification, NotificationStore};
pub use storage::{Disk, InMemoryDisk, StorageDisk, StoredFile, ensure_relative_path};
pub use vite::{vite_dev_tags, vite_manifest_tags};

/// A single admin page authored in the Tabletop Rust DSL.
#[async_trait]
pub trait Page: Any + Send + Sync {
    /// Route slug under the panel prefix (e.g. `""` for dashboard, `"posts"` for `/admin/posts`).
    fn path(&self) -> &str;

    /// Page title shown in the browser tab and header.
    fn title(&self) -> &str;

    /// Optional navigation group name.
    fn nav_group(&self) -> Option<&str> {
        None
    }

    /// Optional Lucide icon name for navigation.
    fn icon(&self) -> Option<&str> {
        None
    }

    /// Optional navigation sort weight (lower comes first).
    fn nav_sort(&self) -> i32 {
        0
    }

    /// Whether this page appears in navigation (defaults to `true` for static paths, `false` for parameterized paths like `posts/{post}/edit`).
    fn in_nav(&self) -> bool {
        !self.path().contains('{')
    }

    /// Optional badge beside the navigation item, such as a count of new rows. Awaited for
    /// every request that renders the navigation, concurrently with the other pages' badges;
    /// `ctx` is the request's (user, locale). An error is logged and the badge left out, never
    /// a failed page.
    ///
    /// ```ignore
    /// async fn nav_badge(&self, _ctx: &RenderContext) -> Result<Option<NavBadge>, AdminError> {
    ///     let new = Lead::query().filter(Lead::status.eq("new")).count().await?;
    ///     Ok((new > 0).then(|| NavBadge::new(new).color(Color::Danger)))
    /// }
    /// ```
    async fn nav_badge(&self, _ctx: &RenderContext) -> Result<Option<NavBadge>, AdminError> {
        Ok(None)
    }

    /// Shell layout name sent to `@tbtop/inertia-admin` (`"admin"` or `"center"` (the sign-in pages)).
    fn layout(&self) -> &str {
        "admin"
    }

    /// Whether unauthenticated visitors may access this page even when `PanelConfig::require_auth` is enabled.
    fn is_public(&self) -> bool {
        false
    }

    /// Whether AI agents reach this page over the panel's MCP server (defaults to `true`; a
    /// public page never does). PHP: `$mcp = false` on the page.
    fn mcp(&self) -> bool {
        true
    }

    /// Whether the current user may access this page (defaults to `true`).
    fn can_view(&self, _ctx: &RenderContext) -> bool {
        true
    }

    /// Builds the page's StructureNode tree using `s`.
    async fn structure(&self, s: &S) -> Result<Node, AdminError>;

    /// This page's URL in the request's panel, e.g.
    /// `PostEditPage::url(&s.ctx, &[("post", &5)])` → `/admin/posts/5/edit`. Each
    /// `{param}` of [`Page::path`] must get a non-empty value (percent-encoded); other
    /// params go to the query string. PHP: `Page::url()`.
    fn url(ctx: &RenderContext, params: &[(&str, &dyn Display)]) -> Result<String, PageUrlError>
    where
        Self: Sized,
    {
        ctx.page_url::<Self>(params)
    }
}

/// Ability registration callback invoked per request on `RenderContext`.
pub type AbilityConfigurer = Arc<dyn Fn(&RenderContext) + Send + Sync>;

/// Helper to build a JSON object from `(key, value)` pairs.
pub fn json_map(pairs: impl IntoIterator<Item = (impl Into<String>, Value)>) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.into(), v);
    }
    m
}
