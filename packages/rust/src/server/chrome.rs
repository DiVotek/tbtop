//! The props every panel page shares: navigation, chrome trees, panel and user.

use std::collections::HashMap;
use std::sync::Arc;

use futures::future::join_all;

use serde_json::{Map, Value, json};

use crate::dsl::{AuthUser, RenderContext, S};
use crate::error::AdminError;

use super::admin::TabletopAdmin;
use super::panel::{NavBadge, NavItem, Page};

impl TabletopAdmin {
    /// The pages in the user's navigation, by `nav_sort`.
    fn nav_pages(&self, ctx: &RenderContext) -> Vec<&Arc<dyn Page>> {
        let mut pages: Vec<_> = self
            .pages
            .iter()
            .filter(|p| p.in_nav() && p.can_view(ctx))
            .collect();
        pages.sort_by_key(|p| p.nav_sort());
        pages
    }

    /// The navigation items the user may see: visible pages by `nav_sort` with their badges
    /// (awaited concurrently), then `extra_nav`.
    pub(crate) async fn navigation(&self, ctx: &RenderContext) -> Vec<NavItem> {
        let pages = self.nav_pages(ctx);
        let badges = join_all(pages.iter().map(|p| badge(p.as_ref(), ctx))).await;
        let mut items: Vec<NavItem> = pages
            .into_iter()
            .zip(badges)
            .map(|(p, badge)| NavItem {
                label: p.title().to_string(),
                href: self.url(p.path()),
                icon: p.icon().map(String::from),
                group: p.nav_group().map(String::from),
                badge: badge.as_ref().map(|b| b.text.clone()),
                badge_color: badge.and_then(|b| b.color),
            })
            .collect();
        items.extend(self.config.extra_nav.clone());
        items
    }

    /// The panel root's target: the first navigation item.
    pub(crate) fn home_href(&self, ctx: &RenderContext) -> Option<String> {
        match self.nav_pages(ctx).first() {
            Some(page) => Some(self.url(page.path())),
            None => self.config.extra_nav.first().map(|item| item.href.clone()),
        }
    }

    /// `tbtop.nav`: ungrouped items first, then groups in first-seen order.
    fn navigation_groups(items: &[NavItem]) -> Vec<Value> {
        let mut order: Vec<String> = Vec::new();
        let mut grouped: HashMap<String, Vec<Value>> = HashMap::new();
        for (idx, item) in items.iter().cloned().enumerate() {
            let key = item.group.clone().unwrap_or_default();
            if !grouped.contains_key(&key) {
                order.push(key.clone());
            }
            grouped.entry(key).or_default().push(nav_wire(item, idx));
        }
        order.sort_by_key(|k| !k.is_empty());
        order
            .into_iter()
            .map(|key| {
                let label = if key.is_empty() {
                    Value::Null
                } else {
                    Value::String(key.clone())
                };
                let items = grouped.remove(&key).unwrap_or_default();
                json!({ "key": key, "group": label, "items": items })
            })
            .collect()
    }

    /// The chrome trees (`header`, `sidebar`, `footer`); `null` without a custom chrome.
    fn serialize_chrome(&self) -> Result<Value, AdminError> {
        let Some(ref chrome) = self.config.chrome else {
            return Ok(Value::Null);
        };
        let s = S::new();
        let area = |name: &str, node: Option<crate::dsl::Node>| -> Result<Value, AdminError> {
            let Some(node) = node else {
                return Ok(Value::Null);
            };
            let value = node.to_value();
            reject_server_actions(&value, name)?;
            Ok(value)
        };
        Ok(json!({
            "header": area("header", chrome.header(&s))?,
            "sidebar": area("sidebar", chrome.sidebar(&s))?,
            "footer": area("footer", chrome.footer(&s))?,
        }))
    }

    /// Props every panel page shares: chrome (`tbtop`), panel, navigation, auth, locale.
    pub(crate) async fn shared_props(
        &self,
        ctx: &RenderContext,
    ) -> Result<Map<String, Value>, AdminError> {
        let config = &self.config;
        let navigation = self.navigation(ctx).await;
        let user = ctx.user.as_ref().map(AuthUser::to_value);
        let environment = config.environment.as_ref().map_or(
            Value::Null,
            |e| json!({ "label": e.label, "color": e.color }),
        );
        let tbtop = json!({
            "panel": config.id,
            "user": user,
            "nav": Self::navigation_groups(&navigation),
            "userMenuItems": config.user_menu_items,
            "chrome": self.serialize_chrome()?,
            "brand": config.brand.name,
            "brandLogo": config.brand.logo,
            "favicon": config.brand.favicon,
            "navigation": config.appearance.layout,
            "appearance": config.appearance.to_wire_value(),
            "environment": environment,
            "prefix": config.prefix,
            "apiBase": format!("{}/api", config.prefix.trim_end_matches('/')),
            "locale": ctx.locale,
            "locales": config.locales,
            "messages": super::translate::client_messages(&ctx.locale, None),
            "contentLocales": config.content_locales,
            "defaultContentLocale": config.default_locale,
            "notifications": { "pollInterval": 30000 },
            "palette": { "hotkey": "mod+k" },
        });
        let mut tbtop = tbtop;
        super::translate::translate_keys_deep(&mut tbtop["nav"], NAV_TEXT);
        super::translate::translate_tree(&mut tbtop["chrome"]);
        let mut navigation = json!(navigation);
        super::translate::translate_keys_deep(&mut navigation, &["label"]);
        let mut props = Map::new();
        props.insert("tbtop".into(), tbtop);
        props.insert("panel".into(), config.to_prop_value());
        props.insert("navigation".into(), navigation);
        props.insert("auth".into(), json!({ "user": user }));
        props.insert("locale".into(), json!(ctx.locale));
        Ok(props)
    }
}

/// The display text of `tbtop.nav`: item labels and group headings (a group's `key` stays).
const NAV_TEXT: &[&str] = &["label", "group"];

fn nav_wire(item: NavItem, order: usize) -> Value {
    let mut wire = Map::new();
    wire.insert("label".into(), Value::String(item.label));
    wire.insert("href".into(), Value::String(item.href));
    wire.insert("order".into(), json!(order));
    if let Some(icon) = item.icon {
        wire.insert("icon".into(), Value::String(icon));
    }
    if let Some(badge) = item.badge {
        wire.insert("badge".into(), Value::String(badge));
        if let Some(color) = item.badge_color {
            wire.insert("badgeColor".into(), Value::String(color));
        }
    }
    Value::Object(wire)
}

/// A page's badge; an error is logged and leaves the badge out.
async fn badge(page: &dyn Page, ctx: &RenderContext) -> Option<NavBadge> {
    match page.nav_badge(ctx).await {
        Ok(badge) => badge,
        Err(err) => {
            tracing::warn!(%err, page = page.path(), "navigation badge failed");
            None
        }
    }
}

/// Chrome trees are page-independent: a server action there could never resolve.
fn reject_server_actions(value: &Value, area: &str) -> Result<(), AdminError> {
    match value {
        Value::Array(items) => items
            .iter()
            .try_for_each(|item| reject_server_actions(item, area)),
        Value::Object(map) => {
            let is_server_action = map.get("kind").and_then(Value::as_str) == Some("action")
                && value.pointer("/options/spec/type").and_then(Value::as_str) == Some("server");
            if is_server_action {
                let name = map.get("name").and_then(Value::as_str).unwrap_or("unnamed");
                return Err(AdminError::internal_message(format!(
                    "Chrome trees are page-independent: server action \"{name}\" in chrome::{area}() cannot resolve outside a page. Use url() or custom() instead of handle()."
                )));
            }
            map.values()
                .try_for_each(|v| reject_server_actions(v, area))
        }
        _ => Ok(()),
    }
}
