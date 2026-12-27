//! Panel configuration: branding, appearance, navigation items, user menu and chrome.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::dsl::{Node, S};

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
    /// The badge's color token (`danger`, `info`, …); ignored without a badge.
    #[serde(rename = "badgeColor", skip_serializing_if = "Option::is_none")]
    pub badge_color: Option<String>,
}

/// The badge beside a page's navigation item ([`Page::nav_badge`](super::Page::nav_badge)):
/// its text (a count, usually) and an optional color token, as PHP's `badge` / `badgeColor`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct NavBadge {
    pub text: String,
    pub color: Option<String>,
}

impl NavBadge {
    /// A badge showing `text` (`NavBadge::new(12)`).
    pub fn new(text: impl std::fmt::Display) -> Self {
        Self {
            text: text.to_string(),
            color: None,
        }
    }

    /// Colors the badge with a theme token (`Color::Danger`, `"info"`).
    pub fn color(mut self, color: impl Into<String>) -> Self {
        self.color = Some(color.into());
        self
    }
}

impl From<&str> for NavBadge {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

impl From<String> for NavBadge {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

impl From<u64> for NavBadge {
    fn from(count: u64) -> Self {
        Self::new(count)
    }
}

impl From<usize> for NavBadge {
    fn from(count: usize) -> Self {
        Self::new(count)
    }
}

impl From<i64> for NavBadge {
    fn from(count: i64) -> Self {
        Self::new(count)
    }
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
    /// The asset version Inertia compares with the client's `X-Inertia-Version`. `None`
    /// (the default) is the hash of the host's Vite manifest, the same version the host's own
    /// Inertia middleware computes, so the two agree when that middleware also wraps the
    /// panel's routes in the `web` group. Set it with [`PanelConfig::inertia_version`].
    pub inertia_version: Option<String>,
    pub head_html: Option<String>,
    /// The client that renders the panel: the embedded prebuilt one by default, or the
    /// host's own build ([`PanelConfig::host_client`]).
    pub client: super::PanelClient,
    pub extra_nav: Vec<NavItem>,
    pub user_menu_items: Vec<UserMenuItem>,
    pub chrome: Option<Arc<dyn Chrome>>,
    /// Ability (see `TabletopAdmin::configure_abilities`) every media-library request must
    /// pass; `None` lets every user who passes the panel's auth use the media API.
    pub media_gate: Option<String>,
    /// MIME patterns (`fnmatch`) the media library stores; empty allows every type. HTML,
    /// the XML family other than SVG are refused whatever this says (PHP `Media\MimePolicy`);
    /// an SVG it accepts is stored sanitized (`TabletopAdmin::svg_sanitizer`).
    pub media_accept: Vec<String>,
    /// The largest file the media library takes, in bytes, by upload, replace or URL import
    /// (PHP `tbtop-admin.media.max_size`, 10 MiB).
    pub media_max_size: u64,
    /// Host patterns (`fnmatch`, `*.example.com`) a URL import may fetch from; empty allows
    /// every public host (PHP `tbtop-admin.media.url_import.allowed_hosts`).
    pub media_import_hosts: Vec<String>,
    /// Seconds a URL import may take (PHP `tbtop-admin.media.url_import.timeout`, 30).
    pub media_import_timeout: u64,
    /// The panel-wide default of a form's "leave with unsaved changes?" prompt (PHP
    /// `Panel::unsavedGuard`, Go `Panel.DisableUnsavedGuard`); a form's own
    /// `unsaved_guard` wins. Set it with [`PanelConfig::unsaved_guard`].
    pub unsaved_guard: bool,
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

/// PHP `MediaUploadLimit::DEFAULT_KILOBYTES` (10 MiB), in bytes.
pub(crate) const DEFAULT_MEDIA_MAX_SIZE: u64 = 10 * 1024 * 1024;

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
            inertia_version: None,
            head_html: None,
            client: super::PanelClient::Embedded,
            extra_nav: Vec::new(),
            user_menu_items: Vec::new(),
            chrome: None,
            media_gate: None,
            media_accept: crate::server::media::mime::DEFAULT_ACCEPT
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            media_max_size: DEFAULT_MEDIA_MAX_SIZE,
            unsaved_guard: true,
            media_import_hosts: Vec::new(),
            media_import_timeout: 30,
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

    /// Pins the panel's Inertia asset version instead of the host's Vite manifest hash. A
    /// host Inertia middleware in the `web` group answers 409 on every visit unless its
    /// `version()` returns the same value.
    pub fn inertia_version(mut self, version: impl Into<String>) -> Self {
        self.inertia_version = Some(version.into());
        self
    }

    /// Renders the panel with the host's own build of `@tbtop/inertia-admin` instead of the
    /// embedded client: the host adds its Vite tags with [`PanelConfig::head_html`] and serves
    /// its build. For a host that develops the client, or registers fields of its own in it.
    pub fn host_client(mut self) -> Self {
        self.client = super::PanelClient::Host;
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

    /// Turns the unsaved-changes prompt of every form in the panel on or off; a form's
    /// own `unsaved_guard` still wins.
    pub fn unsaved_guard(mut self, enabled: bool) -> Self {
        self.unsaved_guard = enabled;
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

    /// The MIME patterns (`fnmatch`, e.g. `image/*`) the media library accepts; an empty
    /// list allows every type but active markup (PHP `tbtop-admin.media.accept`). The
    /// default is PHP's list: images, PDF, text, Office documents, zip, audio and video.
    #[must_use]
    pub fn media_accept<I, P>(mut self, patterns: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: Into<String>,
    {
        self.media_accept = patterns.into_iter().map(Into::into).collect();
        self
    }

    /// The largest file the media library takes, in bytes (PHP `tbtop-admin.media.max_size`,
    /// which is in kilobytes). The default is 10 MiB. A bigger upload is a `422`, a bigger URL
    /// import stops downloading at the limit.
    #[must_use]
    pub fn media_max_size(mut self, bytes: u64) -> Self {
        self.media_max_size = bytes;
        self
    }

    /// The hosts a media URL import may fetch from, as `fnmatch` patterns (`*.example.com`);
    /// empty (the default) allows every host that resolves to public addresses only (PHP
    /// `tbtop-admin.media.url_import.allowed_hosts`).
    #[must_use]
    pub fn media_import_hosts<I, P>(mut self, patterns: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: Into<String>,
    {
        self.media_import_hosts = patterns.into_iter().map(Into::into).collect();
        self
    }

    /// Seconds a media URL import may take (PHP `tbtop-admin.media.url_import.timeout`, 30).
    #[must_use]
    pub fn media_import_timeout(mut self, seconds: u64) -> Self {
        self.media_import_timeout = seconds;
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
