//! The media library: the [`MediaLibrary`] trait behind PHP's `/api/media/*` wire contract,
//! its in-memory implementation and, with the `database` feature, [`SqlMediaLibrary`].

pub(crate) mod api;
#[cfg(any(feature = "database", test))]
mod dimensions;
mod input;
mod memory;
pub(crate) mod mime;
#[cfg(any(feature = "database", test))]
mod sql;
pub mod svg;
pub(crate) mod url_import;
#[cfg(any(feature = "database", test))]
pub mod variants;

pub use memory::InMemoryMediaLibrary;
#[cfg(any(feature = "database", test))]
pub use sql::SqlMediaLibrary;
pub use svg::{DefaultSvgSanitizer, SvgSanitizer};
#[cfg(any(feature = "database", test))]
pub use variants::{ConversionFormat, ConversionProfile};

use async_trait::async_trait;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::error::AdminError;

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
    /// The resized variants, by conversion profile name, in profile order.
    pub sizes: IndexMap<String, MediaSize>,
    pub alt: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

/// One resized variant of an image (PHP `MediaResource::toItem`'s `sizes` entries).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaSize {
    pub url: String,
    pub width: u32,
    pub height: u32,
    pub mime: String,
}

/// Wire-compatible media folder (mirrors PHP `MediaResource::toFolder`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// `name`, `size` or `created_at`; anything else sorts by `created_at`.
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

/// Paginated response for `GET {prefix}/api/media`: the page of items and the folder's
/// child folders.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaListResult {
    pub data: Vec<MediaItem>,
    pub folders: Vec<MediaFolder>,
    pub total: usize,
    pub page: usize,
    #[serde(rename = "perPage")]
    pub per_page: usize,
}

/// A file the media API accepted: a display name, the checked type and the bytes.
#[derive(Debug, Clone)]
pub struct MediaFile {
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// A new library item (PHP `MediaIngest::persist`).
#[derive(Debug, Clone)]
pub struct NewMedia {
    pub file: MediaFile,
    pub folder_id: Option<i64>,
    pub alt: Option<String>,
}

/// The fields a `PATCH {prefix}/api/media/{id}` sets; `None` leaves a field as it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MediaPatch {
    pub name: Option<String>,
    pub alt: Option<Option<String>>,
    pub description: Option<Option<String>>,
    pub tags: Option<Vec<String>>,
    pub folder_id: Option<Option<i64>>,
}

/// The fields a `PATCH {prefix}/api/media/folders/{id}` sets; `None` leaves a field as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderPatch {
    pub name: Option<String>,
    pub parent_id: Option<Option<i64>>,
}

/// What deleting a folder did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderDeletion {
    Deleted,
    NotFound,
    /// The folder still holds items or subfolders, and stays (PHP answers `409`).
    NotEmpty,
}

/// A media library backend (PHP's `Media` / `MediaFolder` models and `MediaIngest`).
///
/// Every method returns the backend's failure as an error (the route answers `500`) rather
/// than an empty or zero-id value; "no such row" is `Ok(None)` / `Ok(false)`.
#[async_trait]
pub trait MediaLibrary: Send + Sync {
    /// One page of a folder's items, with the folder's child folders.
    async fn list(&self, query: &MediaListQuery) -> Result<MediaListResult, AdminError>;

    async fn get(&self, id: i64) -> Result<Option<MediaItem>, AdminError>;

    /// Stores the file (and its resized variants) and creates its row. A failure leaves
    /// neither a row nor a file behind.
    async fn store(&self, media: NewMedia) -> Result<MediaItem, AdminError>;

    async fn update_item(
        &self,
        id: i64,
        patch: MediaPatch,
    ) -> Result<Option<MediaItem>, AdminError>;

    /// Swaps the item's file: the new file and its variants are stored first, then the row
    /// points at them, then the old files are deleted.
    async fn replace_item(&self, id: i64, file: MediaFile)
    -> Result<Option<MediaItem>, AdminError>;

    /// The item's original file.
    async fn bytes(&self, id: i64) -> Result<Option<Vec<u8>>, AdminError>;

    /// Deletes the row and its files; `false` when there is no such item.
    async fn delete_item(&self, id: i64) -> Result<bool, AdminError>;

    /// Every folder, ordered by name (the client builds the tree from them).
    async fn folders(&self) -> Result<Vec<MediaFolder>, AdminError>;

    async fn folder(&self, id: i64) -> Result<Option<MediaFolder>, AdminError>;

    async fn create_folder(
        &self,
        name: String,
        parent_id: Option<i64>,
    ) -> Result<MediaFolder, AdminError>;

    async fn update_folder(
        &self,
        id: i64,
        patch: FolderPatch,
    ) -> Result<Option<MediaFolder>, AdminError>;

    /// Deletes an empty folder.
    async fn delete_folder(&self, id: i64) -> Result<FolderDeletion, AdminError>;

    /// Whether this library keeps its data in the package's `tbtop_media` tables, so the
    /// service provider adds their migrations (only [`SqlMediaLibrary`] does).
    fn uses_package_tables(&self) -> bool {
        false
    }

    /// Builds the conversion variants stored raster images lack, from their originals
    /// (`tbtop:media-regenerate`, PHP's `MediaRegenerator`): for media uploaded before a
    /// profile was added or changed. `only` limits it to the named profiles (an unknown name
    /// is an error); `force` rebuilds existing variants too and deletes the files the new set
    /// no longer uses. SVGs, linked rows and rows whose original is missing or not decodable
    /// are skipped; a row that fails is reported in [`RegenerateReport::failed`] and the rest
    /// go on. A library that keeps no variants answers an error.
    async fn regenerate(
        &self,
        _only: &[String],
        _force: bool,
    ) -> Result<RegenerateReport, AdminError> {
        Err(AdminError::internal_message(
            "this media library does not keep conversion variants",
        ))
    }
}

/// What [`MediaLibrary::regenerate`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RegenerateReport {
    /// Items that got at least one variant.
    pub media: usize,
    /// Variants written.
    pub variants: usize,
    /// One line per item that failed, with why.
    pub failed: Vec<String>,
}
