use std::any::Any;
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::dsl::{AuthUser, Node, RenderContext, S};
use crate::error::{AdminError, StorageError};

use super::page_url::PageUrlError;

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

    /// Optional badge text rendered beside the navigation item (e.g. row count).
    fn nav_badge(&self) -> Option<String> {
        None
    }

    /// Shell layout name sent to `@tbtop/inertia-admin` (`"admin"` or `"auth"`).
    fn layout(&self) -> &str {
        "admin"
    }

    /// Whether unauthenticated visitors may access this page even when `PanelConfig::require_auth` is enabled.
    fn is_public(&self) -> bool {
        false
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

/// Panel branding configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Brand {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub favicon: Option<String>,
}

impl Default for Brand {
    fn default() -> Self {
        Self {
            name: "Tabletop Admin".into(),
            logo: None,
            favicon: None,
        }
    }
}

/// Panel appearance configuration (mirrors PHP `ConfiguresAppearance`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Appearance {
    /// Navigation shell layout: `sidebar`, `topbar`, `topbar-sidebar`, `rail-sidebar`.
    pub layout: String,
    /// Allow or disable the dark-mode toggle (default: `true`).
    #[serde(rename = "darkMode")]
    pub dark_mode: bool,
    /// Initial theme when visitor has no saved preference: `light`, `dark`, `system`.
    #[serde(rename = "defaultTheme")]
    pub default_theme: String,
    /// Shell density: `default` or `compact`.
    pub density: String,
    /// Optional centered content max-width token (`sm`..`7xl`, `full`, `prose`).
    #[serde(rename = "maxWidth", skip_serializing_if = "Option::is_none")]
    pub max_width: Option<String>,
    /// Shadcn style preset: `vega`, `nova`, `maia`, `lyra`, `mira`, `luma`, `sera`, `rhea`.
    #[serde(rename = "stylePreset")]
    pub style_preset: String,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            layout: "sidebar".into(),
            dark_mode: true,
            default_theme: "system".into(),
            density: "default".into(),
            max_width: None,
            style_preset: "vega".into(),
        }
    }
}

impl Appearance {
    pub const STYLE_PRESETS: &'static [&'static str] = &[
        "vega", "nova", "maia", "lyra", "mira", "luma", "sera", "rhea",
    ];

    /// The CSS scope class placed on `<html>`, e.g. `style-preset-vega`.
    pub fn style_preset_class(&self) -> String {
        format!("style-preset-{}", self.style_preset)
    }

    /// Sparse `tbtop.appearance` wire payload; returns `null` when all values are defaults.
    pub fn to_wire_value(&self) -> Value {
        let mut map = Map::new();
        if !self.dark_mode {
            map.insert("darkMode".into(), Value::Bool(false));
        }
        if self.default_theme != "system" {
            map.insert(
                "defaultTheme".into(),
                Value::String(self.default_theme.clone()),
            );
        }
        if let Some(ref w) = self.max_width {
            map.insert("maxWidth".into(), Value::String(w.clone()));
        }
        if self.density != "default" {
            map.insert("density".into(), Value::String(self.density.clone()));
        }
        if self.style_preset != "vega" {
            map.insert(
                "stylePreset".into(),
                Value::String(self.style_preset.clone()),
            );
        }
        if map.is_empty() {
            Value::Null
        } else {
            Value::Object(map)
        }
    }
}

/// Environment badge shown in the shell header (`tbtop.environment`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvironmentIndicator {
    pub label: String,
    pub color: String,
}

/// Navigation item rendered in the panel sidebar/topbar.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavItem {
    pub label: String,
    pub href: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
}

/// Custom profile-dropdown entry rendered alongside built-in theme/locale/logout controls.
/// Link-only because chrome trees are page-independent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserMenuItem {
    pub label: String,
    pub href: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(rename = "newTab", skip_serializing_if = "std::ops::Not::not")]
    pub new_tab: bool,
}

impl UserMenuItem {
    pub fn new(label: impl Into<String>, href: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            href: href.into(),
            icon: None,
            new_tab: false,
        }
    }

    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn new_tab(mut self) -> Self {
        self.new_tab = true;
        self
    }
}

/// Per-panel shell chrome authored in the structure DSL (mirrors PHP `Chrome`).
///
/// Override `header`, `sidebar`, or `footer` to customize or replace shell areas.
/// Chrome trees are page-independent: server-closure actions (`Action::handle`) are rejected
/// at serialization time — use `url()` or `custom()` actions instead.
pub trait Chrome: Send + Sync {
    fn header(&self, s: &S) -> Option<Node> {
        let header = s
            .flex()
            .align(crate::dsl::Align::Center)
            .schema([s.user_menu(None)]);
        Some(crate::dsl::IntoNode::into_node(header))
    }

    fn sidebar(&self, s: &S) -> Option<Node> {
        Some(s.stack((s.logo(), s.nav_menu())))
    }

    fn footer(&self, _s: &S) -> Option<Node> {
        None
    }
}

/// Stock admin shell chrome matching PHP's default `Chrome`.
#[derive(Debug, Default, Clone)]
pub struct DefaultChrome;

impl Chrome for DefaultChrome {}

/// Configuration for a Tabletop admin panel.
#[derive(Clone)]
pub struct PanelConfig {
    pub id: String,
    pub prefix: String,
    pub brand: Brand,
    pub appearance: Appearance,
    pub environment: Option<EnvironmentIndicator>,
    pub default_locale: String,
    pub locales: Vec<String>,
    pub content_locales: Vec<String>,
    pub login_url: Option<String>,
    pub require_auth: bool,
    pub inertia_component: String,
    pub inertia_version: String,
    pub head_html: Option<String>,
    pub extra_nav: Vec<NavItem>,
    pub user_menu_items: Vec<UserMenuItem>,
    pub chrome: Option<Arc<dyn Chrome>>,
    /// Ability (see `TabletopAdmin::configure_abilities`) every media-library request must
    /// pass; `None` lets every user who passes the panel's auth use the media API.
    pub media_gate: Option<String>,
}

impl std::fmt::Debug for PanelConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PanelConfig")
            .field("id", &self.id)
            .field("prefix", &self.prefix)
            .field("brand", &self.brand)
            .field("appearance", &self.appearance)
            .field("environment", &self.environment)
            .field("has_custom_chrome", &self.chrome.is_some())
            .finish()
    }
}

impl Default for PanelConfig {
    fn default() -> Self {
        Self {
            id: "admin".into(),
            prefix: "/admin".into(),
            brand: Brand::default(),
            appearance: Appearance::default(),
            environment: None,
            default_locale: "en".into(),
            locales: vec!["en".into()],
            content_locales: vec!["en".into()],
            login_url: None,
            require_auth: false,
            inertia_component: "admin/page".into(),
            inertia_version: "1".into(),
            head_html: None,
            extra_nav: Vec::new(),
            user_menu_items: Vec::new(),
            chrome: None,
            media_gate: None,
        }
    }
}

impl PanelConfig {
    pub fn new(id: impl Into<String>, prefix: impl Into<String>) -> Self {
        let mut prefix = prefix.into();
        if !prefix.starts_with('/') {
            prefix.insert(0, '/');
        }
        while prefix.len() > 1 && prefix.ends_with('/') {
            prefix.pop();
        }
        Self {
            id: id.into(),
            prefix,
            ..Self::default()
        }
    }

    pub fn brand_name(mut self, name: impl Into<String>) -> Self {
        self.brand.name = name.into();
        self
    }

    pub fn brand_logo(mut self, url: impl Into<String>) -> Self {
        self.brand.logo = Some(url.into());
        self
    }

    pub fn favicon(mut self, url: impl Into<String>) -> Self {
        self.brand.favicon = Some(url.into());
        self
    }

    pub fn head_html(mut self, html: impl Into<String>) -> Self {
        self.head_html = Some(html.into());
        self
    }

    /// Sets custom shell chrome (header/sidebar/footer authored in the DSL).
    pub fn chrome(mut self, chrome: impl Chrome + 'static) -> Self {
        self.chrome = Some(Arc::new(chrome));
        self
    }

    /// Sets custom link-only entries in the profile dropdown.
    pub fn user_menu_items(mut self, items: impl IntoIterator<Item = UserMenuItem>) -> Self {
        self.user_menu_items = items.into_iter().collect();
        self
    }

    pub fn layout(mut self, layout: impl Into<String>) -> Self {
        self.appearance.layout = layout.into();
        self
    }

    pub fn dark_mode(mut self, enabled: bool) -> Self {
        self.appearance.dark_mode = enabled;
        self
    }

    pub fn default_theme_mode(mut self, mode: impl Into<String>) -> Self {
        self.appearance.default_theme = mode.into();
        self
    }

    pub fn max_content_width(mut self, width: impl Into<String>) -> Self {
        self.appearance.max_width = Some(width.into());
        self
    }

    pub fn density(mut self, mode: impl Into<String>) -> Self {
        self.appearance.density = mode.into();
        self
    }

    pub fn style_preset(mut self, style: impl Into<String>) -> Self {
        let style = style.into();
        assert!(
            Appearance::STYLE_PRESETS.contains(&style.as_str()),
            "Unknown style preset \"{style}\". Expected one of: {}",
            Appearance::STYLE_PRESETS.join(", ")
        );
        self.appearance.style_preset = style;
        self
    }

    pub fn environment_indicator(
        mut self,
        label: impl Into<String>,
        color: impl Into<String>,
    ) -> Self {
        self.environment = Some(EnvironmentIndicator {
            label: label.into(),
            color: color.into(),
        });
        self
    }

    pub fn locales(mut self, locales: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.locales = locales.into_iter().map(Into::into).collect();
        self
    }

    pub fn content_locales(mut self, locales: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.content_locales = locales.into_iter().map(Into::into).collect();
        self
    }

    pub fn require_auth(mut self, login_url: impl Into<String>) -> Self {
        self.require_auth = true;
        self.login_url = Some(login_url.into());
        self
    }

    /// Restricts the media API (`{prefix}/api/media/*`) to users the named ability allows;
    /// everyone else gets `403` (PHP `PanelConfig::mediaGate`).
    #[must_use]
    pub fn media_gate(mut self, ability: impl Into<String>) -> Self {
        self.media_gate = Some(ability.into());
        self
    }

    pub fn to_prop_value(&self) -> Value {
        json!({
            "id": self.id,
            "prefix": self.prefix,
            "brand": self.brand,
            "appearance": self.appearance,
            "locales": self.locales,
            "contentLocales": self.content_locales,
        })
    }
}

/// Notification record shown in the header bell (matches PHP `NotificationProjection`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notification {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default)]
    pub actions: Vec<Value>,
    pub level: String,
    pub read: bool,
    #[serde(rename = "readAt", default)]
    pub read_at: Option<String>,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

impl Notification {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            body: None,
            icon: None,
            color: Some("info".into()),
            actions: Vec::new(),
            level: "info".into(),
            read: false,
            read_at: None,
            created_at: "2026-12-01T00:00:00Z".into(),
        }
    }

    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }

    pub fn color(mut self, color: impl Into<String>) -> Self {
        let c = color.into();
        self.level = c.clone();
        self.color = Some(c);
        self
    }

    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn created_at(mut self, ts: impl Into<String>) -> Self {
        self.created_at = ts.into();
        self
    }
}

#[async_trait]
pub trait NotificationStore: Send + Sync {
    async fn list(&self, user: Option<&AuthUser>) -> Vec<Notification>;
    async fn mark_read(&self, user: Option<&AuthUser>, id: Option<&str>);
    async fn delete(&self, _user: Option<&AuthUser>, _id: &str) {}
    async fn clear(&self, _user: Option<&AuthUser>) {}
}

#[derive(Debug, Clone, Default)]
pub struct InMemoryNotificationStore {
    items: Arc<RwLock<Vec<Notification>>>,
}

impl InMemoryNotificationStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&self, notification: Notification) {
        self.items
            .write()
            .expect("notifications lock")
            .push(notification);
    }
}

#[async_trait]
impl NotificationStore for InMemoryNotificationStore {
    async fn list(&self, _user: Option<&AuthUser>) -> Vec<Notification> {
        self.items.read().expect("notifications lock").clone()
    }

    async fn mark_read(&self, _user: Option<&AuthUser>, id: Option<&str>) {
        let mut guard = self.items.write().expect("notifications lock");
        for item in guard.iter_mut() {
            if id.is_none() || id == Some(item.id.as_str()) {
                item.read = true;
                if item.read_at.is_none() {
                    item.read_at = Some("2026-12-01T00:00:00Z".into());
                }
            }
        }
    }

    async fn delete(&self, _user: Option<&AuthUser>, id: &str) {
        self.items
            .write()
            .expect("notifications lock")
            .retain(|n| n.id != id);
    }

    async fn clear(&self, _user: Option<&AuthUser>) {
        self.items.write().expect("notifications lock").clear();
    }
}

/// A stored upload as the client receives it (`{path, url}`); `url` is the public disk URL,
/// or a short-lived signed view URL for a private field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredFile {
    pub path: String,
    pub url: String,
}

/// Storage abstraction for `upload` fields.
///
/// `path` arguments are relative paths the panel built itself (`{directory}/{name}`);
/// implementations must still refuse absolute paths and `..` segments.
#[async_trait]
pub trait Disk: Send + Sync {
    /// Stores `bytes` at `path`, replacing any file there.
    async fn put(&self, path: &str, bytes: Vec<u8>) -> Result<(), StorageError>;

    /// The file at `path`, or `None` when there is none.
    async fn get(&self, path: &str) -> Result<Option<Vec<u8>>, StorageError>;

    /// The public URL of a file on a public disk (`/storage/{path}` by default).
    fn url(&self, path: &str) -> String {
        format!("/storage/{path}")
    }
}

/// Rejects absolute paths, `..`, and empty segments.
pub fn ensure_relative_path(path: &str) -> Result<(), StorageError> {
    let valid = !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && path
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..");
    if valid {
        Ok(())
    } else {
        Err(StorageError::InvalidPath(path.to_string()))
    }
}

/// In-memory [`Disk`] for tests and prototypes.
#[derive(Debug, Clone, Default)]
pub struct InMemoryDisk {
    files: Arc<RwLock<HashMap<String, Vec<u8>>>>,
}

impl InMemoryDisk {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl Disk for InMemoryDisk {
    async fn put(&self, path: &str, bytes: Vec<u8>) -> Result<(), StorageError> {
        ensure_relative_path(path)?;
        self.files
            .write()
            .expect("disk lock")
            .insert(path.to_string(), bytes);
        Ok(())
    }

    async fn get(&self, path: &str) -> Result<Option<Vec<u8>>, StorageError> {
        ensure_relative_path(path)?;
        Ok(self.files.read().expect("disk lock").get(path).cloned())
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

/// Generates Vite dev-server `<script>` tags with React Fast Refresh preamble.
pub fn vite_dev_tags(origin: &str, entry: &str) -> String {
    let origin = origin.trim_end_matches('/');
    let refresh = format!(
        "import RefreshRuntime from \"{origin}/@react-refresh\";\
         RefreshRuntime.injectIntoGlobalHook(window);\
         window.$RefreshReg$ = () => {{}};\
         window.$RefreshSig$ = () => (type) => type;\
         window.__vite_plugin_react_preamble_installed__ = true;"
    );
    format!(
        "<script type=\"module\">{refresh}</script>\
         <script type=\"module\" src=\"{origin}/@vite/client\"></script>\
         <script type=\"module\" src=\"{origin}/{entry}\"></script>"
    )
}

/// Generates production `<link>` and `<script>` tags from a Vite manifest JSON file.
pub fn vite_manifest_tags(
    manifest_path: impl AsRef<std::path::Path>,
    entry: &str,
    base: &str,
) -> Result<String, String> {
    let raw = std::fs::read_to_string(manifest_path.as_ref())
        .map_err(|e| format!("Failed to read Vite manifest: {e}"))?;
    let manifest: HashMap<String, Value> =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid Vite manifest JSON: {e}"))?;
    let chunk = manifest
        .get(entry)
        .ok_or_else(|| format!("Entry \"{entry}\" not found in Vite manifest."))?;

    let mut tags = Vec::new();
    let collect_css = |c: &Value, out: &mut Vec<String>| {
        if let Some(css) = c.get("css").and_then(Value::as_array) {
            for file in css.iter().filter_map(Value::as_str) {
                out.push(format!("<link rel=\"stylesheet\" href=\"{base}{file}\">"));
            }
        }
    };

    collect_css(chunk, &mut tags);
    if let Some(imports) = chunk.get("imports").and_then(Value::as_array) {
        for key in imports.iter().filter_map(Value::as_str) {
            if let Some(imported) = manifest.get(key) {
                collect_css(imported, &mut tags);
                if let Some(file) = imported.get("file").and_then(Value::as_str) {
                    tags.push(format!(
                        "<link rel=\"modulepreload\" href=\"{base}{file}\">"
                    ));
                }
            }
        }
    }
    if let Some(file) = chunk.get("file").and_then(Value::as_str) {
        tags.push(format!(
            "<script type=\"module\" src=\"{base}{file}\"></script>"
        ));
    }
    Ok(tags.join(""))
}
