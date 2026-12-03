//! Media library trait and default in-memory implementation matching PHP's `/api/media/*` wire contract.

pub(crate) mod api;
#[cfg(any(feature = "database", test))]
mod dimensions;
pub(crate) mod mime;
#[cfg(any(feature = "database", test))]
mod sql;
mod url_import;

#[cfg(any(feature = "database", test))]
pub use sql::SqlMediaLibrary;

use std::collections::HashMap;
use std::sync::RwLock;
use std::sync::atomic::{AtomicI64, Ordering};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Wire-compatible media item (mirrors PHP `MediaResource::toItem`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaItem {
    pub id: i64,
    pub name: String,
    #[serde(rename = "folderId")]
    pub folder_id: Option<i64>,
    pub mime: String,
    pub size: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub url: String,
    pub sizes: HashMap<String, Value>,
    pub alt: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

/// Wire-compatible media folder (mirrors PHP `MediaResource::toFolder`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaFolder {
    pub id: i64,
    pub name: String,
    #[serde(rename = "parentId")]
    pub parent_id: Option<i64>,
}

/// Query parameters for listing media items (`GET {prefix}/api/media`).
#[derive(Debug, Clone)]
pub struct MediaListQuery {
    pub folder_id: Option<i64>,
    pub search: Option<String>,
    pub sort: String,
    pub dir: String,
    pub page: usize,
    pub per_page: usize,
}

impl Default for MediaListQuery {
    fn default() -> Self {
        Self {
            folder_id: None,
            search: None,
            sort: "created_at".into(),
            dir: "desc".into(),
            page: 1,
            per_page: 24,
        }
    }
}

/// Paginated response for `GET {prefix}/api/media`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaListResult {
    pub data: Vec<MediaItem>,
    pub folders: Vec<MediaFolder>,
    pub total: usize,
    pub page: usize,
    #[serde(rename = "perPage")]
    pub per_page: usize,
}

/// Host-implementable media library storage backend (mirrors PHP `Media` / `MediaFolder` models).
#[async_trait]
pub trait MediaLibrary: Send + Sync {
    async fn list(&self, query: &MediaListQuery) -> MediaListResult;
    async fn get(&self, id: i64) -> Option<MediaItem>;
    async fn create_item(
        &self,
        name: String,
        mime: String,
        size: u64,
        url: String,
        folder_id: Option<i64>,
    ) -> MediaItem;
    async fn update_item(&self, id: i64, patch: &Map<String, Value>) -> Option<MediaItem>;
    async fn replace_item(
        &self,
        id: i64,
        name: String,
        mime: String,
        bytes: Vec<u8>,
    ) -> Option<MediaItem> {
        let mut patch = Map::new();
        patch.insert("name".into(), Value::String(name));
        let _ = (mime, bytes);
        self.update_item(id, &patch).await
    }
    /// Writes the item's file; `false` when it could not be stored (no row, a disk error).
    async fn store_bytes(&self, _id: i64, _bytes: Vec<u8>) -> bool {
        true
    }
    async fn get_bytes(&self, _id: i64) -> Option<Vec<u8>> {
        None
    }
    async fn delete_item(&self, id: i64) -> bool;

    async fn list_folders(&self, parent_id: Option<i64>) -> Vec<MediaFolder>;
    /// The new folder; `id` 0 when it could not be stored (the route answers 500).
    async fn create_folder(&self, name: String, parent_id: Option<i64>) -> MediaFolder;
    async fn update_folder(&self, id: i64, name: String) -> Option<MediaFolder>;
    async fn delete_folder(&self, id: i64) -> bool;

    /// Whether this library keeps its data in the package's `tbtop_media` tables, so the
    /// service provider adds their migrations (only [`SqlMediaLibrary`] does).
    fn uses_package_tables(&self) -> bool {
        false
    }
}

/// In-memory [`MediaLibrary`] for demos, prototyping, and contract tests.
#[derive(Default)]
pub struct InMemoryMediaLibrary {
    next_id: AtomicI64,
    next_folder_id: AtomicI64,
    items: RwLock<Vec<MediaItem>>,
    bytes: RwLock<HashMap<i64, Vec<u8>>>,
    folders: RwLock<Vec<MediaFolder>>,
}

impl InMemoryMediaLibrary {
    pub fn new() -> Self {
        Self {
            next_id: AtomicI64::new(1),
            next_folder_id: AtomicI64::new(1),
            items: RwLock::new(Vec::new()),
            bytes: RwLock::new(HashMap::new()),
            folders: RwLock::new(Vec::new()),
        }
    }
}

#[async_trait]
impl MediaLibrary for InMemoryMediaLibrary {
    async fn list(&self, query: &MediaListQuery) -> MediaListResult {
        let mut items: Vec<MediaItem> = self
            .items
            .read()
            .expect("media items lock")
            .iter()
            .filter(|m| m.folder_id == query.folder_id)
            .filter(|m| {
                query
                    .search
                    .as_deref()
                    .map(|s| s.is_empty() || m.name.to_lowercase().contains(&s.to_lowercase()))
                    .unwrap_or(true)
            })
            .cloned()
            .collect();

        items.sort_by(|a, b| {
            let ord = match query.sort.as_str() {
                "name" => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                "size" => a.size.cmp(&b.size),
                _ => a.id.cmp(&b.id),
            };
            if query.dir.eq_ignore_ascii_case("asc") {
                ord
            } else {
                ord.reverse()
            }
        });

        let total = items.len();
        let page = query.page.max(1);
        let per_page = query.per_page.clamp(1, 200);
        let start = (page - 1) * per_page;
        let data = items.into_iter().skip(start).take(per_page).collect();
        let folders = self.list_folders(query.folder_id).await;

        MediaListResult {
            data,
            folders,
            total,
            page,
            per_page,
        }
    }

    async fn get(&self, id: i64) -> Option<MediaItem> {
        self.items
            .read()
            .expect("media items lock")
            .iter()
            .find(|m| m.id == id)
            .cloned()
    }

    async fn create_item(
        &self,
        name: String,
        mime: String,
        size: u64,
        url: String,
        folder_id: Option<i64>,
    ) -> MediaItem {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let item = MediaItem {
            id,
            name,
            folder_id,
            mime,
            size,
            width: None,
            height: None,
            url,
            sizes: HashMap::new(),
            alt: None,
            description: None,
            tags: Vec::new(),
            created_at: "2026-12-01T00:00:00Z".into(),
        };
        self.items
            .write()
            .expect("media items lock")
            .push(item.clone());
        item
    }

    async fn update_item(&self, id: i64, patch: &Map<String, Value>) -> Option<MediaItem> {
        let mut guard = self.items.write().expect("media items lock");
        let item = guard.iter_mut().find(|m| m.id == id)?;
        if let Some(name) = patch.get("name").and_then(Value::as_str) {
            item.name = name.to_string();
        }
        if let Some(alt) = patch.get("alt") {
            item.alt = alt.as_str().map(String::from);
        }
        if let Some(desc) = patch.get("description") {
            item.description = desc.as_str().map(String::from);
        }
        if let Some(fid) = patch.get("folderId").or_else(|| patch.get("folder_id")) {
            item.folder_id = fid.as_i64();
        }
        if let Some(tags) = patch.get("tags").and_then(Value::as_array) {
            item.tags = tags
                .iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect();
        }
        Some(item.clone())
    }

    async fn replace_item(
        &self,
        id: i64,
        name: String,
        mime: String,
        bytes: Vec<u8>,
    ) -> Option<MediaItem> {
        let size = bytes.len() as u64;
        self.bytes
            .write()
            .expect("media bytes lock")
            .insert(id, bytes);
        let mut guard = self.items.write().expect("media items lock");
        let item = guard.iter_mut().find(|m| m.id == id)?;
        item.name = name;
        item.mime = mime;
        item.size = size;
        Some(item.clone())
    }

    async fn store_bytes(&self, id: i64, bytes: Vec<u8>) -> bool {
        self.bytes
            .write()
            .expect("media bytes lock")
            .insert(id, bytes);
        true
    }

    async fn get_bytes(&self, id: i64) -> Option<Vec<u8>> {
        self.bytes
            .read()
            .expect("media bytes lock")
            .get(&id)
            .cloned()
    }

    async fn delete_item(&self, id: i64) -> bool {
        self.bytes.write().expect("media bytes lock").remove(&id);
        let mut guard = self.items.write().expect("media items lock");
        let before = guard.len();
        guard.retain(|m| m.id != id);
        guard.len() < before
    }

    async fn list_folders(&self, parent_id: Option<i64>) -> Vec<MediaFolder> {
        let mut folders: Vec<MediaFolder> = self
            .folders
            .read()
            .expect("media folders lock")
            .iter()
            .filter(|f| f.parent_id == parent_id)
            .cloned()
            .collect();
        folders.sort_by_key(|f| f.name.to_lowercase());
        folders
    }

    async fn create_folder(&self, name: String, parent_id: Option<i64>) -> MediaFolder {
        let id = self.next_folder_id.fetch_add(1, Ordering::SeqCst);
        let folder = MediaFolder {
            id,
            name,
            parent_id,
        };
        self.folders
            .write()
            .expect("media folders lock")
            .push(folder.clone());
        folder
    }

    async fn update_folder(&self, id: i64, name: String) -> Option<MediaFolder> {
        let mut guard = self.folders.write().expect("media folders lock");
        let folder = guard.iter_mut().find(|f| f.id == id)?;
        folder.name = name;
        Some(folder.clone())
    }

    async fn delete_folder(&self, id: i64) -> bool {
        let mut guard = self.folders.write().expect("media folders lock");
        let before = guard.len();
        guard.retain(|f| f.id != id);
        guard.len() < before
    }
}
