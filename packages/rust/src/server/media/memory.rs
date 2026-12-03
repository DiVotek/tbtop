//! [`InMemoryMediaLibrary`]: the media library for demos, prototypes and contract tests.

use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;

use super::{
    FolderDeletion, FolderPatch, MediaFile, MediaFolder, MediaItem, MediaLibrary, MediaListQuery,
    MediaListResult, MediaPatch, NewMedia,
};
use crate::error::AdminError;

/// In-memory [`MediaLibrary`] (lost on restart). Files are kept in memory and served only
/// by the download route; it makes no resized variants.
#[derive(Default)]
pub struct InMemoryMediaLibrary {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    next_id: i64,
    next_folder_id: i64,
    items: Vec<MediaItem>,
    bytes: HashMap<i64, Vec<u8>>,
    folders: Vec<MediaFolder>,
}

impl InMemoryMediaLibrary {
    pub fn new() -> Self {
        Self::default()
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn by_name(folders: &mut [MediaFolder]) {
    folders.sort_by_key(|f| f.name.to_lowercase());
}

#[async_trait]
impl MediaLibrary for InMemoryMediaLibrary {
    async fn list(&self, query: &MediaListQuery) -> Result<MediaListResult, AdminError> {
        let state = self.state();
        let term = query
            .search
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase);
        let mut items: Vec<MediaItem> = state
            .items
            .iter()
            .filter(|m| m.folder_id == query.folder_id)
            .filter(|m| {
                term.as_ref()
                    .is_none_or(|t| m.name.to_lowercase().contains(t))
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
        let data = items
            .into_iter()
            .skip(page.saturating_sub(1).saturating_mul(per_page))
            .take(per_page)
            .collect();
        let mut folders: Vec<MediaFolder> = state
            .folders
            .iter()
            .filter(|f| f.parent_id == query.folder_id)
            .cloned()
            .collect();
        by_name(&mut folders);
        Ok(MediaListResult {
            data,
            folders,
            total,
            page,
            per_page,
        })
    }

    async fn get(&self, id: i64) -> Result<Option<MediaItem>, AdminError> {
        Ok(self.state().items.iter().find(|m| m.id == id).cloned())
    }

    async fn store(&self, media: NewMedia) -> Result<MediaItem, AdminError> {
        let mut state = self.state();
        state.next_id += 1;
        let id = state.next_id;
        let NewMedia {
            file,
            folder_id,
            alt,
        } = media;
        let item = MediaItem {
            id,
            url: format!("/storage/media/{}", file.name),
            name: file.name,
            folder_id,
            mime: file.mime,
            size: file.bytes.len() as u64,
            width: None,
            height: None,
            sizes: Default::default(),
            alt,
            description: None,
            tags: Vec::new(),
            created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
        };
        state.bytes.insert(id, file.bytes);
        state.items.push(item.clone());
        Ok(item)
    }

    async fn update_item(
        &self,
        id: i64,
        patch: MediaPatch,
    ) -> Result<Option<MediaItem>, AdminError> {
        let mut state = self.state();
        let Some(item) = state.items.iter_mut().find(|m| m.id == id) else {
            return Ok(None);
        };
        if let Some(name) = patch.name {
            item.name = name;
        }
        if let Some(alt) = patch.alt {
            item.alt = alt;
        }
        if let Some(description) = patch.description {
            item.description = description;
        }
        if let Some(tags) = patch.tags {
            item.tags = tags;
        }
        if let Some(folder_id) = patch.folder_id {
            item.folder_id = folder_id;
        }
        Ok(Some(item.clone()))
    }

    async fn replace_item(
        &self,
        id: i64,
        file: MediaFile,
    ) -> Result<Option<MediaItem>, AdminError> {
        let mut state = self.state();
        let Some(item) = state.items.iter_mut().find(|m| m.id == id) else {
            return Ok(None);
        };
        item.url = format!("/storage/media/{}", file.name);
        item.name = file.name;
        item.mime = file.mime;
        item.size = file.bytes.len() as u64;
        let item = item.clone();
        state.bytes.insert(id, file.bytes);
        Ok(Some(item))
    }

    async fn bytes(&self, id: i64) -> Result<Option<Vec<u8>>, AdminError> {
        Ok(self.state().bytes.get(&id).cloned())
    }

    async fn delete_item(&self, id: i64) -> Result<bool, AdminError> {
        let mut state = self.state();
        state.bytes.remove(&id);
        let before = state.items.len();
        state.items.retain(|m| m.id != id);
        Ok(state.items.len() < before)
    }

    async fn folders(&self) -> Result<Vec<MediaFolder>, AdminError> {
        let mut folders = self.state().folders.clone();
        by_name(&mut folders);
        Ok(folders)
    }

    async fn folder(&self, id: i64) -> Result<Option<MediaFolder>, AdminError> {
        Ok(self.state().folders.iter().find(|f| f.id == id).cloned())
    }

    async fn create_folder(
        &self,
        name: String,
        parent_id: Option<i64>,
    ) -> Result<MediaFolder, AdminError> {
        let mut state = self.state();
        state.next_folder_id += 1;
        let folder = MediaFolder {
            id: state.next_folder_id,
            name,
            parent_id,
        };
        state.folders.push(folder.clone());
        Ok(folder)
    }

    async fn update_folder(
        &self,
        id: i64,
        patch: FolderPatch,
    ) -> Result<Option<MediaFolder>, AdminError> {
        let mut state = self.state();
        let Some(folder) = state.folders.iter_mut().find(|f| f.id == id) else {
            return Ok(None);
        };
        if let Some(name) = patch.name {
            folder.name = name;
        }
        if let Some(parent_id) = patch.parent_id {
            folder.parent_id = parent_id;
        }
        Ok(Some(folder.clone()))
    }

    async fn delete_folder(&self, id: i64) -> Result<FolderDeletion, AdminError> {
        let mut state = self.state();
        if !state.folders.iter().any(|f| f.id == id) {
            return Ok(FolderDeletion::NotFound);
        }
        let in_use = state.items.iter().any(|m| m.folder_id == Some(id))
            || state.folders.iter().any(|f| f.parent_id == Some(id));
        if in_use {
            return Ok(FolderDeletion::NotEmpty);
        }
        state.folders.retain(|f| f.id != id);
        Ok(FolderDeletion::Deleted)
    }
}
