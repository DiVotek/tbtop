//! Database notifications of the header bell and their store.

use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::dsl::AuthUser;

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
