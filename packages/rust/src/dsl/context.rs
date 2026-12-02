use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use serde_json::Value;

use crate::server::Page;
use crate::server::page_url::{PageUrlError, PageUrls};

/// Authenticated user snapshot available to pages, actions, and gates.
#[derive(Debug, Clone, Default)]
pub struct AuthUser {
    pub id: String,
    pub name: String,
    pub email: String,
    pub extra: serde_json::Map<String, Value>,
}

impl AuthUser {
    pub fn new(id: impl Into<String>, name: impl Into<String>, email: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            email: email.into(),
            extra: serde_json::Map::new(),
        }
    }

    pub fn to_value(&self) -> Value {
        let mut map = self.extra.clone();
        map.insert("id".into(), Value::String(self.id.clone()));
        map.insert("name".into(), Value::String(self.name.clone()));
        map.insert("email".into(), Value::String(self.email.clone()));
        Value::Object(map)
    }
}

pub type AbilityFn = Arc<dyn Fn(Option<&AuthUser>, &[Value]) -> bool + Send + Sync>;

/// Per-request rendering and authorization context.
#[derive(Clone)]
pub struct RenderContext {
    pub user: Option<AuthUser>,
    pub locale: String,
    pub content_locales: Vec<String>,
    pub unsaved_guard: bool,
    pub params: HashMap<String, String>,
    abilities: Arc<RwLock<HashMap<String, AbilityFn>>>,
    pub(crate) page_urls: Arc<PageUrls>,
}

impl Default for RenderContext {
    fn default() -> Self {
        Self {
            user: None,
            locale: "en".into(),
            content_locales: vec![],
            unsaved_guard: true,
            params: HashMap::new(),
            abilities: Arc::new(RwLock::new(HashMap::new())),
            page_urls: Arc::default(),
        }
    }
}

impl std::fmt::Debug for RenderContext {
    // Gate checks are closures; list the defined ability names instead.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RenderContext")
            .field("user", &self.user)
            .field("locale", &self.locale)
            .field("content_locales", &self.content_locales)
            .field("unsaved_guard", &self.unsaved_guard)
            .field("params", &self.params)
            .field(
                "abilities",
                &self
                    .abilities
                    .read()
                    .map(|m| m.keys().cloned().collect::<Vec<_>>())
                    .unwrap_or_default(),
            )
            .finish()
    }
}

impl RenderContext {
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params.get(name).map(String::as_str)
    }

    /// The URL of page `P` in this request's panel (see [`Page::url`]).
    pub fn page_url<P: Page>(
        &self,
        params: &[(&str, &dyn std::fmt::Display)],
    ) -> Result<String, PageUrlError> {
        self.page_urls.to::<P>(params)
    }

    pub fn define_ability(
        &self,
        name: impl Into<String>,
        check: impl Fn(Option<&AuthUser>, &[Value]) -> bool + Send + Sync + 'static,
    ) {
        self.abilities
            .write()
            .expect("abilities lock")
            .insert(name.into(), Arc::new(check));
    }

    pub fn allows(&self, ability: &str, args: &[Value]) -> bool {
        let map = self.abilities.read().expect("abilities lock");
        match map.get(ability) {
            Some(check) => check(self.user.as_ref(), args),
            None => false,
        }
    }
}
