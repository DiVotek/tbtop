use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::dsl::{AuthUser, Node, RenderContext, S};

/// A single admin page authored in the Tabletop Rust DSL.
pub trait Page: Send + Sync {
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

    /// Whether the current user may access this page (defaults to `true`).
    fn can_view(&self, _ctx: &RenderContext) -> bool {
        true
    }

    /// Builds the page's StructureNode tree using `s`.
    fn structure(&self, s: &S) -> Node;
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

/// Panel appearance configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Appearance {
    pub layout: String,
    pub theme: String,
    pub density: String,
    #[serde(rename = "maxWidth")]
    pub max_width: String,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            layout: "sidebar".into(),
            theme: "system".into(),
            density: "comfortable".into(),
            max_width: "7xl".into(),
        }
    }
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

/// Configuration for a Tabletop admin panel.
#[derive(Debug, Clone)]
pub struct PanelConfig {
    pub id: String,
    pub prefix: String,
    pub brand: Brand,
    pub appearance: Appearance,
    pub default_locale: String,
    pub locales: Vec<String>,
    pub content_locales: Vec<String>,
    pub login_url: Option<String>,
    pub require_auth: bool,
    pub inertia_component: String,
    pub inertia_version: String,
    pub extra_nav: Vec<NavItem>,
}

impl Default for PanelConfig {
    fn default() -> Self {
        Self {
            id: "admin".into(),
            prefix: "/admin".into(),
            brand: Brand::default(),
            appearance: Appearance::default(),
            default_locale: "en".into(),
            locales: vec!["en".into()],
            content_locales: vec!["en".into()],
            login_url: None,
            require_auth: false,
            inertia_component: "tbtop/AdminPage".into(),
            inertia_version: "1".into(),
            extra_nav: Vec::new(),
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

    pub fn layout(mut self, layout: impl Into<String>) -> Self {
        self.appearance.layout = layout.into();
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

/// Notification record shown in the header bell.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notification {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    pub level: String,
    pub read: bool,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

#[async_trait]
pub trait NotificationStore: Send + Sync {
    async fn list(&self, user: Option<&AuthUser>) -> Vec<Notification>;
    async fn mark_read(&self, user: Option<&AuthUser>, id: Option<&str>);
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
            }
        }
    }
}

/// Stored upload metadata returned to the client.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredFile {
    pub path: String,
    pub url: String,
    pub name: String,
    pub size: usize,
}

/// Storage abstraction for `upload` fields.
#[async_trait]
pub trait Disk: Send + Sync {
    async fn put(
        &self,
        directory: &str,
        filename: &str,
        bytes: Vec<u8>,
    ) -> Result<StoredFile, String>;
    async fn get(&self, path: &str) -> Option<Vec<u8>>;
}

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
    async fn put(
        &self,
        directory: &str,
        filename: &str,
        bytes: Vec<u8>,
    ) -> Result<StoredFile, String> {
        let dir = directory.trim_matches('/');
        let path = if dir.is_empty() {
            filename.to_string()
        } else {
            format!("{dir}/{filename}")
        };
        let size = bytes.len();
        self.files
            .write()
            .expect("disk lock")
            .insert(path.clone(), bytes);
        Ok(StoredFile {
            url: format!("/storage/{path}"),
            path,
            name: filename.to_string(),
            size,
        })
    }

    async fn get(&self, path: &str) -> Option<Vec<u8>> {
        self.files.read().expect("disk lock").get(path).cloned()
    }
}

/// Host-supplied user resolver hook (packages never register auth guards themselves).
pub type UserResolver = Arc<dyn Fn(&HashMap<String, String>) -> Option<AuthUser> + Send + Sync>;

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
