//! [`SqlMediaLibrary`]: the media library on `tbtop_media` / `tbtop_media_folders`, the
//! tables PHP's `Media` and `MediaFolder` models use, with the files on a [`Disk`].

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use indexmap::IndexMap;
use laravel::db::{Connection, Order, Values, col};
use serde_json::{Map, Value, json};

use super::variants::{self, ConversionProfile, StoredVariant};
use super::{
    FolderDeletion, FolderPatch, MediaFile, MediaFolder, MediaItem, MediaLibrary, MediaListQuery,
    MediaListResult, MediaPatch, MediaSize, NewMedia, RegenerateReport,
};
use crate::error::{AdminError, DriverError};
use crate::server::panel::{Disk, StorageDisk};
use crate::server::sql_driver::ConnectionRef;
use crate::server::sql_driver::row::JsonRow;

const MEDIA: &str = "tbtop_media";
const FOLDERS: &str = "tbtop_media_folders";
const ITEM_COLUMNS: [&str; 14] = [
    "id",
    "folder_id",
    "name",
    "disk",
    "path",
    "mime",
    "size",
    "width",
    "height",
    "sizes",
    "alt",
    "description",
    "tags",
    "created_at",
];
const FOLDER_COLUMNS: [&str; 3] = ["id", "name", "parent_id"];

/// A [`MediaLibrary`] on Laravel for Rust's database, sharing PHP tbtop/admin's tables, so a
/// site that reads `tbtop_media` (tbtop/cms) finds what the panel uploads.
///
/// - Files go to `tbtop-media/{random}.{ext}` on the library's disk (the `public` storage
///   disk by default, served at `/storage`), the extension taken from the stored type.
/// - A raster image gets resized variants by the conversion profiles (PHP's defaults:
///   `thumb` 320x320, `sm` 640, `md` 1024, `lg` 1600, WebP), stored next to it and listed
///   in `sizes`.
/// - Replacing a file or deleting an item deletes the old files and variants.
/// - A row's URL and files come from the disk its `disk` column names: the library's own,
///   or one added with [`SqlMediaLibrary::read_disk`]. A row on a disk the library does not
///   know has no URL and no bytes.
///
/// [`TabletopServiceProvider`](crate::TabletopServiceProvider) adds the tables' migrations
/// for a panel on this library.
///
/// ```no_run
/// use std::sync::Arc;
/// use tbtop_admin::{PanelConfig, TabletopAdmin};
/// use tbtop_admin::server::SqlMediaLibrary;
///
/// let admin = TabletopAdmin::new(PanelConfig::new("admin", "/admin"))
///     .media(Arc::new(SqlMediaLibrary::new()));
/// ```
///
/// `tbtop:media-regenerate` (registered by the service provider) builds the variants rows
/// stored before a profile was added or changed: [`MediaLibrary::regenerate`].
#[must_use]
pub struct SqlMediaLibrary {
    connection: ConnectionRef,
    disk_name: String,
    disks: HashMap<String, Arc<dyn Disk>>,
    profiles: IndexMap<String, ConversionProfile>,
}

impl Default for SqlMediaLibrary {
    fn default() -> Self {
        Self::new()
    }
}

/// A database failure: the route answers `500`.
fn failed(error: laravel::Error) -> AdminError {
    AdminError::Driver(DriverError::Backend(error.into()))
}

fn now() -> String {
    laravel::time::Timestamp::now()
        .strftime("%Y-%m-%d %H:%M:%S")
        .to_string()
}

/// `tbtop-media/{40 random}.{ext}`, the shape PHP's `$file->store('tbtop-media')` gives, with
/// the extension of the stored type.
fn new_path(file: &MediaFile) -> String {
    let ext = super::mime::extension(&file.mime, &file.name);
    format!("tbtop-media/{}.{ext}", laravel::str::random(40))
}

/// A JSON column as stored (text on SQLite and MySQL, JSON on PostgreSQL).
fn json_column(row: &Map<String, Value>, key: &str) -> Value {
    match row.get(key) {
        Some(Value::String(s)) => serde_json::from_str(s).unwrap_or(Value::Null),
        Some(other) => other.clone(),
        None => Value::Null,
    }
}

fn stored_sizes(row: &Map<String, Value>) -> IndexMap<String, StoredVariant> {
    serde_json::from_value(json_column(row, "sizes")).unwrap_or_default()
}

fn folder(JsonRow(row): JsonRow) -> MediaFolder {
    MediaFolder {
        id: row.get("id").and_then(Value::as_i64).unwrap_or(0),
        name: row
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        parent_id: row.get("parent_id").and_then(Value::as_i64),
    }
}

/// The files a stored upload left on its disk, deleted again when what follows fails.
struct Stored<'a> {
    disk: &'a dyn Disk,
    path: String,
    sizes: IndexMap<String, StoredVariant>,
}

impl Stored<'_> {
    async fn discard(&self) {
        if self.path.is_empty() {
            return variants::delete_all(self.disk, self.sizes.values()).await;
        }
        if let Err(e) = self.disk.delete(&self.path).await {
            tracing::warn!(path = %self.path, error = %e, "media.file_delete_failed");
        }
        variants::delete_all(self.disk, self.sizes.values()).await;
    }
}

impl SqlMediaLibrary {
    /// The app's default connection; files on the `public` disk.
    pub fn new() -> Self {
        Self {
            connection: ConnectionRef::Default,
            disk_name: "public".into(),
            disks: HashMap::from([(
                "public".to_string(),
                Arc::new(StorageDisk::public()) as Arc<dyn Disk>,
            )]),
            profiles: variants::default_profiles(),
        }
    }

    /// The library on this connection handle (a test database).
    pub fn on(connection: Connection) -> Self {
        Self {
            connection: ConnectionRef::Handle(connection),
            ..Self::new()
        }
    }

    /// New files go to `disk`, recorded in the `disk` column as `name` (PHP
    /// `tbtop-admin.media.disk`).
    pub fn disk(mut self, name: impl Into<String>, disk: Arc<dyn Disk>) -> Self {
        self.disk_name = name.into();
        self.disks.insert(self.disk_name.clone(), disk);
        self
    }

    /// Rows whose `disk` column is `name` read, replace and delete their files on `disk`
    /// (files stored before the library moved to another disk, or by another app).
    pub fn read_disk(mut self, name: impl Into<String>, disk: Arc<dyn Disk>) -> Self {
        self.disks.insert(name.into(), disk);
        self
    }

    /// The conversion profiles every uploaded raster image gets variants for, replacing
    /// PHP's defaults; none turns variants off.
    pub fn profiles<N: Into<String>>(
        mut self,
        profiles: impl IntoIterator<Item = (N, ConversionProfile)>,
    ) -> Self {
        self.profiles = profiles
            .into_iter()
            .map(|(name, profile)| (name.into(), profile))
            .collect();
        self
    }

    fn db(&self) -> Result<Connection, AdminError> {
        self.connection.resolve().map_err(AdminError::Driver)
    }

    fn own_disk(&self) -> &dyn Disk {
        &*self.disks[&self.disk_name]
    }

    /// The disk the row's `disk` column names, when the library has it.
    fn disk_of(&self, row: &Map<String, Value>) -> Option<&dyn Disk> {
        let name = row.get("disk").and_then(Value::as_str);
        let found = self.disks.get(name.unwrap_or(&self.disk_name));
        if found.is_none() {
            tracing::warn!(disk = ?name, "tbtop-admin: media row on a disk the library does not know");
        }
        found.map(|disk| &**disk)
    }

    fn item(&self, row: &Map<String, Value>) -> MediaItem {
        let int = |key: &str| row.get(key).and_then(Value::as_i64);
        let text = |key: &str| row.get(key).and_then(Value::as_str).map(str::to_string);
        let disk = self.disk_of(row);
        let url = |path: &str| match disk {
            Some(disk) if !path.is_empty() => disk.url(path),
            _ => String::new(),
        };
        let sizes = stored_sizes(row)
            .into_iter()
            .map(|(name, v)| {
                let size = MediaSize {
                    url: url(&v.path),
                    width: v.width,
                    height: v.height,
                    mime: v.mime,
                };
                (name, size)
            })
            .collect();
        let tags = json_column(row, "tags")
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        MediaItem {
            id: int("id").unwrap_or(0),
            name: text("name").unwrap_or_default(),
            folder_id: int("folder_id"),
            mime: text("mime").unwrap_or_default(),
            size: int("size").unwrap_or(0).max(0) as u64,
            width: int("width").and_then(|w| u32::try_from(w).ok()),
            height: int("height").and_then(|h| u32::try_from(h).ok()),
            url: url(&text("path").unwrap_or_default()),
            sizes,
            alt: text("alt"),
            description: text("description"),
            tags,
            created_at: text("created_at").map(|t| iso8601(&t)).unwrap_or_default(),
        }
    }

    async fn row(&self, id: i64) -> Result<Option<Map<String, Value>>, AdminError> {
        let found: Option<JsonRow> = self
            .db()?
            .table(MEDIA)
            .select(ITEM_COLUMNS)
            .filter(col("id").eq(id))
            .first()
            .await
            .map_err(failed)?;
        Ok(found.map(|JsonRow(row)| row))
    }

    async fn update(&self, table: &str, id: i64, values: Values) -> Result<(), AdminError> {
        self.db()?
            .table(table)
            .filter(col("id").eq(id))
            .update(values.set("updated_at", now()))
            .await
            .map(drop)
            .map_err(failed)
    }

    /// Writes the file and its variants to the library's disk, or nothing on failure.
    async fn put(&self, file: &MediaFile) -> Result<Stored<'_>, AdminError> {
        let disk = self.own_disk();
        let path = new_path(file);
        disk.put(&path, file.bytes.clone()).await?;
        match variants::generate(disk, &path, &file.bytes, &self.profiles).await {
            Ok(sizes) => Ok(Stored { disk, path, sizes }),
            Err(e) => {
                // No row will point at the original; don't orphan it.
                let _ = disk.delete(&path).await;
                Err(e.into())
            }
        }
    }

    /// The row's columns for a stored file.
    fn file_values(&self, file: &MediaFile, stored: &Stored<'_>) -> Values {
        let (width, height) = super::dimensions::of(&file.bytes).unzip();
        Values::new()
            .set("name", file.name.clone())
            .set("disk", self.disk_name.clone())
            .set("path", stored.path.clone())
            .set("mime", file.mime.chars().take(100).collect::<String>())
            .set("size", file.bytes.len() as i64)
            .set("width", width.map(i64::from))
            .set("height", height.map(i64::from))
            .set("sizes", json!(stored.sizes).to_string())
    }
}

/// A `Y-m-d H:i:s` database timestamp as ISO 8601 (PHP's `toIso8601String`, in UTC).
fn iso8601(stamp: &str) -> String {
    chrono::NaiveDateTime::parse_from_str(stamp, "%Y-%m-%d %H:%M:%S")
        .map(|t| {
            t.and_utc()
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
        })
        .unwrap_or_else(|_| stamp.to_string())
}

/// The list's sort: `name`, `size` or `created_at` (any other column), `asc` or else `desc`.
fn list_order(query: &MediaListQuery) -> Order {
    let column = match query.sort.as_str() {
        "name" | "size" | "created_at" => query.sort.as_str(),
        _ => "created_at",
    };
    if query.dir.eq_ignore_ascii_case("asc") {
        col(column).asc()
    } else {
        col(column).desc()
    }
}

#[async_trait]
impl MediaLibrary for SqlMediaLibrary {
    async fn list(&self, query: &MediaListQuery) -> Result<MediaListResult, AdminError> {
        let page = query.page.max(1);
        let per_page = query.per_page.clamp(1, 200);
        let db = self.db()?;
        let mut items = db.table(MEDIA).filter(match query.folder_id {
            Some(id) => col("folder_id").eq(id),
            None => col("folder_id").is_null(),
        });
        if let Some(term) = query.search.as_deref().filter(|s| !s.is_empty()) {
            // `%` and `_` in the term match only themselves.
            items = items.filter(col("name").contains(term));
        }
        let total = items.clone().count().await.map_err(failed)? as usize;
        let order = list_order(query);
        let offset = page.saturating_sub(1).saturating_mul(per_page);
        // A page past the end reads nothing (and an offset over i64 would not bind).
        let rows: Vec<JsonRow> = if offset >= total {
            Vec::new()
        } else {
            items
                .select(ITEM_COLUMNS)
                .order_by(order)
                // A stable page when the sort column ties.
                .order_by(col("id").desc())
                .limit(per_page as u64)
                .offset(offset as u64)
                .get()
                .await
                .map_err(failed)?
        };
        let folders: Vec<JsonRow> = db
            .table(FOLDERS)
            .select(FOLDER_COLUMNS)
            .filter(match query.folder_id {
                Some(id) => col("parent_id").eq(id),
                None => col("parent_id").is_null(),
            })
            .order_by(col("name").asc())
            .get()
            .await
            .map_err(failed)?;
        Ok(MediaListResult {
            data: rows.iter().map(|JsonRow(row)| self.item(row)).collect(),
            folders: folders.into_iter().map(folder).collect(),
            total,
            page,
            per_page,
        })
    }

    async fn get(&self, id: i64) -> Result<Option<MediaItem>, AdminError> {
        Ok(self.row(id).await?.map(|row| self.item(&row)))
    }

    async fn store(&self, media: NewMedia) -> Result<MediaItem, AdminError> {
        let stored = self.put(&media.file).await?;
        let stamp = now();
        let values = self
            .file_values(&media.file, &stored)
            .set("folder_id", media.folder_id)
            .set("alt", media.alt)
            .set("tags", "[]")
            .set("created_at", stamp.clone())
            .set("updated_at", stamp);
        let inserted = match self.db() {
            Ok(db) => db
                .table(MEDIA)
                .insert_get_id(values, "id")
                .await
                .map_err(failed),
            Err(e) => Err(e),
        };
        let id = match inserted {
            Ok(id) => id,
            Err(e) => {
                stored.discard().await;
                return Err(e);
            }
        };
        match self.get(id).await {
            Ok(Some(item)) => Ok(item),
            // Stored but unreadable: drop the row, and its files only once the row is gone,
            // so a failing database never leaves a row without its file.
            read => {
                let removed = match self.db() {
                    Ok(db) => db
                        .table(MEDIA)
                        .filter(col("id").eq(id))
                        .delete()
                        .await
                        .is_ok(),
                    Err(_) => false,
                };
                if removed {
                    stored.discard().await;
                }
                Err(read.err().unwrap_or_else(|| {
                    AdminError::internal_message(format!(
                        "media {id} was stored but cannot be read"
                    ))
                }))
            }
        }
    }

    async fn update_item(
        &self,
        id: i64,
        patch: MediaPatch,
    ) -> Result<Option<MediaItem>, AdminError> {
        if self.row(id).await?.is_none() {
            return Ok(None);
        }
        let mut values = Values::new();
        if let Some(name) = patch.name {
            values = values.set("name", name);
        }
        if let Some(alt) = patch.alt {
            values = values.set("alt", alt);
        }
        if let Some(description) = patch.description {
            values = values.set("description", description);
        }
        if let Some(tags) = patch.tags {
            values = values.set("tags", json!(tags).to_string());
        }
        if let Some(folder_id) = patch.folder_id {
            values = values.set("folder_id", folder_id);
        }
        self.update(MEDIA, id, values).await?;
        self.get(id).await
    }

    async fn replace_item(
        &self,
        id: i64,
        file: MediaFile,
    ) -> Result<Option<MediaItem>, AdminError> {
        let Some(old) = self.row(id).await? else {
            return Ok(None);
        };
        let stored = self.put(&file).await?;
        // The new file is on this library's disk, whichever disk held the old one.
        if let Err(e) = self
            .update(MEDIA, id, self.file_values(&file, &stored))
            .await
        {
            stored.discard().await;
            return Err(e);
        }
        // Only now that the row points at the new files are the old ones dropped.
        if let Some(disk) = self.disk_of(&old) {
            let path = old.get("path").and_then(Value::as_str).unwrap_or_default();
            let old_files = Stored {
                disk,
                path: path.to_string(),
                sizes: stored_sizes(&old),
            };
            if !path.is_empty() {
                old_files.discard().await;
            }
        }
        self.get(id).await
    }

    async fn bytes(&self, id: i64) -> Result<Option<Vec<u8>>, AdminError> {
        let Some(row) = self.row(id).await? else {
            return Ok(None);
        };
        let (Some(disk), Some(path)) =
            (self.disk_of(&row), row.get("path").and_then(Value::as_str))
        else {
            return Ok(None);
        };
        Ok(disk.get(path).await?)
    }

    /// The row goes first; its files are deleted once it is gone. A file that cannot be
    /// deleted then is logged and left behind: a stray file is harmless, a row pointing at a
    /// deleted file is not (a rollback could not bring the file back).
    async fn delete_item(&self, id: i64) -> Result<bool, AdminError> {
        let Some(row) = self.row(id).await? else {
            return Ok(false);
        };
        let deleted = self
            .db()?
            .table(MEDIA)
            .filter(col("id").eq(id))
            .delete()
            .await
            .map_err(failed)?;
        if deleted == 0 {
            return Ok(false);
        }
        if let Some(disk) = self.disk_of(&row) {
            let path = row.get("path").and_then(Value::as_str).unwrap_or_default();
            let files = Stored {
                disk,
                path: path.to_string(),
                sizes: stored_sizes(&row),
            };
            files.discard().await;
        }
        Ok(true)
    }

    async fn folders(&self) -> Result<Vec<MediaFolder>, AdminError> {
        let rows: Vec<JsonRow> = self
            .db()?
            .table(FOLDERS)
            .select(FOLDER_COLUMNS)
            .order_by(col("name").asc())
            .order_by(col("id").asc())
            .get()
            .await
            .map_err(failed)?;
        Ok(rows.into_iter().map(folder).collect())
    }

    async fn folder(&self, id: i64) -> Result<Option<MediaFolder>, AdminError> {
        let found: Option<JsonRow> = self
            .db()?
            .table(FOLDERS)
            .select(FOLDER_COLUMNS)
            .filter(col("id").eq(id))
            .first()
            .await
            .map_err(failed)?;
        Ok(found.map(folder))
    }

    async fn create_folder(
        &self,
        name: String,
        parent_id: Option<i64>,
    ) -> Result<MediaFolder, AdminError> {
        let stamp = now();
        let values = Values::new()
            .set("name", name.clone())
            .set("parent_id", parent_id)
            .set("created_at", stamp.clone())
            .set("updated_at", stamp);
        let id = self
            .db()?
            .table(FOLDERS)
            .insert_get_id(values, "id")
            .await
            .map_err(failed)?;
        Ok(MediaFolder {
            id,
            name,
            parent_id,
        })
    }

    async fn update_folder(
        &self,
        id: i64,
        patch: FolderPatch,
    ) -> Result<Option<MediaFolder>, AdminError> {
        if self.folder(id).await?.is_none() {
            return Ok(None);
        }
        let mut values = Values::new();
        if let Some(name) = patch.name {
            values = values.set("name", name);
        }
        if let Some(parent_id) = patch.parent_id {
            values = values.set("parent_id", parent_id);
        }
        self.update(FOLDERS, id, values).await?;
        self.folder(id).await
    }

    /// Checks and deletes in one transaction, so an item moved in meanwhile is not orphaned
    /// (the `nullOnDelete` keys would move it to the root).
    async fn delete_folder(&self, id: i64) -> Result<FolderDeletion, AdminError> {
        let db = self.db()?;
        // Queries on `db` join the transaction it opened in this task (laravel-rust's
        // per-handle transaction level); `queries_on_the_handle_join_its_transaction` checks it.
        db.transaction(async |_tx| {
            let exists = db.table(FOLDERS).filter(col("id").eq(id)).count().await? > 0;
            if !exists {
                return Ok(FolderDeletion::NotFound);
            }
            let items = db
                .table(MEDIA)
                .filter(col("folder_id").eq(id))
                .count()
                .await?;
            let children = db
                .table(FOLDERS)
                .filter(col("parent_id").eq(id))
                .count()
                .await?;
            if items + children > 0 {
                return Ok(FolderDeletion::NotEmpty);
            }
            db.table(FOLDERS).filter(col("id").eq(id)).delete().await?;
            Ok(FolderDeletion::Deleted)
        })
        .await
        .map_err(failed)
    }

    fn uses_package_tables(&self) -> bool {
        true
    }

    async fn regenerate(
        &self,
        only: &[String],
        force: bool,
    ) -> Result<RegenerateReport, AdminError> {
        self.regenerate_all(only, force).await
    }
}

#[path = "regenerate.rs"]
mod regenerate;

#[cfg(test)]
#[path = "sql_tests.rs"]
mod tests;
