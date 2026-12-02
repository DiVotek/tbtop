//! [`SqlMediaLibrary`]: the media library on `tbtop_media` / `tbtop_media_folders`, the
//! tables PHP's `Media` and `MediaFolder` models use, with the files on a [`Disk`].

use std::sync::Arc;

use async_trait::async_trait;
use laravel::db::{AnyConnection, Values, col};
use serde_json::{Map, Value, json};

use super::{MediaFolder, MediaItem, MediaLibrary, MediaListQuery, MediaListResult};
use crate::server::panel::{Disk, StorageDisk};
use crate::server::sql_driver::ConnectionRef;
use crate::server::sql_driver::row::JsonRow;

const MEDIA: &str = "tbtop_media";
const FOLDERS: &str = "tbtop_media_folders";
const ITEM_COLUMNS: [&str; 13] = [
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
];

/// A [`MediaLibrary`] on Laravel for Rust's database, sharing PHP tbtop/admin's tables, so a
/// site that reads `tbtop_media` (tbtop/cms) finds what the panel uploads. Files go to
/// `tbtop-media/{random}.{ext}` on the disk (the `public` storage disk by default, served
/// at `/storage`), the extension taken from the stored type, not the client's file name.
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
/// Not ported from PHP: resized variants (`sizes` stays empty), SVG sanitizing (the upload
/// route refuses SVG) and file deletion with the row or on replace. URL import downloads the
/// file (the media API's `import-url`, with its host guards) and stores it like an upload.
#[must_use]
pub struct SqlMediaLibrary {
    connection: ConnectionRef,
    disk_name: String,
    disk: Arc<dyn Disk>,
}

impl Default for SqlMediaLibrary {
    fn default() -> Self {
        Self::new()
    }
}

impl SqlMediaLibrary {
    /// The app's default connection; files on the `public` disk.
    pub fn new() -> Self {
        Self {
            connection: ConnectionRef::Default,
            disk_name: "public".into(),
            disk: Arc::new(StorageDisk::public()),
        }
    }

    /// The library on this connection handle (a test database).
    pub fn on(connection: AnyConnection) -> Self {
        Self {
            connection: ConnectionRef::Handle(connection),
            ..Self::new()
        }
    }

    /// Files on `disk`, recorded in the `disk` column as `name`.
    pub fn disk(mut self, name: impl Into<String>, disk: Arc<dyn Disk>) -> Self {
        self.disk_name = name.into();
        self.disk = disk;
        self
    }

    fn db(&self) -> Option<AnyConnection> {
        self.connection
            .resolve()
            .inspect_err(|e| tracing::warn!(error = %e, "media.connection_failed"))
            .ok()
    }

    fn item(&self, row: Map<String, Value>) -> MediaItem {
        let int = |key: &str| row.get(key).and_then(Value::as_i64);
        let text = |key: &str| row.get(key).and_then(Value::as_str).map(str::to_string);
        let json = |key: &str| match row.get(key) {
            Some(Value::String(s)) => serde_json::from_str(s).unwrap_or(Value::Null),
            Some(other) => other.clone(),
            None => Value::Null,
        };
        let path = text("path").unwrap_or_default();
        let sizes = match json("sizes") {
            Value::Object(map) => map.into_iter().collect(),
            _ => Default::default(),
        };
        let tags = json("tags")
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
            url: if path.is_empty() || !self.owns(&row) {
                String::new()
            } else {
                self.disk.url(&path)
            },
            sizes,
            alt: text("alt"),
            description: text("description"),
            tags,
            created_at: text("created_at").unwrap_or_default(),
        }
    }

    /// Whether the row's file is on this library's disk. A row another app stored on a
    /// disk this library does not have gets no URL and no bytes rather than wrong ones.
    fn owns(&self, row: &Map<String, Value>) -> bool {
        let disk = row.get("disk").and_then(Value::as_str);
        let owns = disk.is_none_or(|d| d == self.disk_name);
        if !owns {
            tracing::warn!(disk = ?disk, expected = %self.disk_name, "tbtop-admin: media row on another disk");
        }
        owns
    }

    async fn row(&self, id: i64) -> Option<Map<String, Value>> {
        let found: Option<JsonRow> = self
            .db()?
            .table(MEDIA)
            .select(
                ITEM_COLUMNS
                    .iter()
                    .copied()
                    .chain(["created_at"])
                    .collect::<Vec<_>>(),
            )
            .filter(col("id").eq(id))
            .first()
            .await
            .inspect_err(|e| tracing::warn!(id, error = %e, "media.read_failed"))
            .ok()?;
        found.map(|JsonRow(row)| row)
    }

    async fn folder(&self, id: i64) -> Option<MediaFolder> {
        let found: Option<JsonRow> = self
            .db()?
            .table(FOLDERS)
            .select(["id", "name", "parent_id"])
            .filter(col("id").eq(id))
            .first()
            .await
            .ok()?;
        found.map(|JsonRow(row)| folder(&row))
    }

    async fn update(&self, table: &str, id: i64, values: Values) -> bool {
        let Some(db) = self.db() else { return false };
        db.table(table)
            .filter(col("id").eq(id))
            .update(values.set("updated_at", now()))
            .await
            .inspect_err(|e| tracing::warn!(id, error = %e, "media.write_failed"))
            .is_ok()
    }
}

fn folder(row: &Map<String, Value>) -> MediaFolder {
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

fn now() -> String {
    laravel::time::Timestamp::now()
        .strftime("%Y-%m-%d %H:%M:%S")
        .to_string()
}

/// `tbtop-media/{40 random}.{ext}`, the shape PHP's `$file->store('tbtop-media')` gives, with
/// the extension of the stored type.
fn new_path(name: &str, mime: &str) -> String {
    let ext = super::mime::extension(mime, name);
    format!("tbtop-media/{}.{ext}", laravel::str::random(40))
}

#[async_trait]
impl MediaLibrary for SqlMediaLibrary {
    async fn list(&self, query: &MediaListQuery) -> MediaListResult {
        let page = query.page.max(1);
        let per_page = query.per_page.clamp(1, 200);
        let folders = self.list_folders(query.folder_id).await;
        let empty = MediaListResult {
            data: Vec::new(),
            folders: folders.clone(),
            total: 0,
            page,
            per_page,
        };
        let Some(db) = self.db() else { return empty };
        let mut base = db.table(MEDIA).filter(match query.folder_id {
            Some(id) => col("folder_id").eq(id),
            None => col("folder_id").is_null(),
        });
        if let Some(term) = query.search.as_deref().filter(|s| !s.is_empty()) {
            // `%` and `_` in the term match only themselves.
            base = base.filter(col("name").contains(term));
        }
        let total = match base.clone().count().await {
            Ok(total) => total as usize,
            Err(e) => {
                tracing::warn!(error = %e, "media.list_failed");
                return empty;
            }
        };
        let column = match query.sort.as_str() {
            "name" | "size" | "created_at" => query.sort.as_str(),
            _ => "id",
        };
        let order = if query.dir.eq_ignore_ascii_case("asc") {
            col(column).asc()
        } else {
            col(column).desc()
        };
        let rows: Vec<JsonRow> = base
            .select(
                ITEM_COLUMNS
                    .iter()
                    .copied()
                    .chain(["created_at"])
                    .collect::<Vec<_>>(),
            )
            .order_by(order)
            .order_by(col("id").desc())
            .limit(per_page as u64)
            .offset(page.saturating_sub(1).saturating_mul(per_page) as u64)
            .get()
            .await
            .unwrap_or_default();
        MediaListResult {
            data: rows
                .into_iter()
                .map(|JsonRow(row)| self.item(row))
                .collect(),
            folders,
            total,
            page,
            per_page,
        }
    }

    async fn get(&self, id: i64) -> Option<MediaItem> {
        self.row(id).await.map(|row| self.item(row))
    }

    async fn create_item(
        &self,
        name: String,
        mime: String,
        size: u64,
        _url: String,
        folder_id: Option<i64>,
    ) -> MediaItem {
        let stamp = now();
        let values = Values::new()
            .set("folder_id", folder_id)
            .set("name", name.clone())
            .set("disk", self.disk_name.clone())
            .set("path", new_path(&name, &mime))
            .set("mime", mime.chars().take(100).collect::<String>())
            .set("size", size as i64)
            .set("sizes", "{}")
            .set("tags", "[]")
            .set("created_at", stamp.clone())
            .set("updated_at", stamp);
        let id = match self.db() {
            Some(db) => db
                .table(MEDIA)
                .insert_get_id(values, "id")
                .await
                .unwrap_or_else(|e| {
                    tracing::warn!(error = %e, "media.create_failed");
                    0
                }),
            None => 0,
        };
        match self.get(id).await {
            Some(item) => item,
            None => {
                // Inserted but unreadable: drop the row so no fileless item is listed.
                if id != 0 {
                    self.delete_item(id).await;
                }
                self.item(Map::from_iter([
                    ("name".into(), json!(name)),
                    ("mime".into(), json!(mime)),
                ]))
            }
        }
    }

    async fn update_item(&self, id: i64, patch: &Map<String, Value>) -> Option<MediaItem> {
        self.row(id).await?;
        let mut values = Values::new();
        if let Some(name) = patch.get("name").and_then(Value::as_str) {
            values = values.set("name", name.to_string());
        }
        for key in ["alt", "description"] {
            if let Some(value) = patch.get(key) {
                values = values.set(key, value.as_str().map(str::to_string));
            }
        }
        if let Some(folder) = patch.get("folderId").or_else(|| patch.get("folder_id")) {
            values = values.set("folder_id", folder.as_i64());
        }
        if let Some(tags) = patch.get("tags").and_then(Value::as_array) {
            let tags: Vec<&str> = tags.iter().filter_map(Value::as_str).collect();
            values = values.set("tags", json!(tags).to_string());
        }
        self.update(MEDIA, id, values).await;
        self.get(id).await
    }

    async fn replace_item(
        &self,
        id: i64,
        name: String,
        mime: String,
        bytes: Vec<u8>,
    ) -> Option<MediaItem> {
        self.row(id).await?;
        let path = new_path(&name, &mime);
        if let Err(e) = self.disk.put(&path, bytes.clone()).await {
            tracing::warn!(id, error = %e, "media.store_failed");
            return None;
        }
        let (width, height) = super::dimensions::of(&bytes).unzip();
        // The new file is on this library's disk, whichever disk held the old one.
        let values = Values::new()
            .set("name", name)
            .set("mime", mime)
            .set("disk", self.disk_name.clone())
            .set("path", path)
            .set("size", bytes.len() as i64)
            .set("width", width.map(i64::from))
            .set("height", height.map(i64::from))
            .set("sizes", "{}");
        if !self.update(MEDIA, id, values).await {
            tracing::warn!(id, "media.replace_failed");
            return None;
        }
        self.get(id).await
    }

    async fn store_bytes(&self, id: i64, bytes: Vec<u8>) -> bool {
        let Some(row) = self.row(id).await.filter(|row| self.owns(row)) else {
            return false;
        };
        let Some(path) = row.get("path").and_then(Value::as_str) else {
            return false;
        };
        if let Err(e) = self.disk.put(path, bytes.clone()).await {
            tracing::warn!(id, error = %e, "media.store_failed");
            return false;
        }
        // The row's size is the stored bytes', whatever the caller declared.
        let mut values = Values::new().set("size", bytes.len() as i64);
        if let Some((width, height)) = super::dimensions::of(&bytes) {
            values = values
                .set("width", i64::from(width))
                .set("height", i64::from(height));
        }
        self.update(MEDIA, id, values).await;
        true
    }

    async fn get_bytes(&self, id: i64) -> Option<Vec<u8>> {
        let row = self.row(id).await?;
        if !self.owns(&row) {
            return None;
        }
        let path = row.get("path").and_then(Value::as_str)?;
        self.disk.get(path).await.ok().flatten()
    }

    async fn delete_item(&self, id: i64) -> bool {
        let Some(db) = self.db() else { return false };
        db.table(MEDIA)
            .filter(col("id").eq(id))
            .delete()
            .await
            .is_ok_and(|n| n > 0)
    }

    async fn list_folders(&self, parent_id: Option<i64>) -> Vec<MediaFolder> {
        let Some(db) = self.db() else {
            return Vec::new();
        };
        let rows: Vec<JsonRow> = db
            .table(FOLDERS)
            .select(["id", "name", "parent_id"])
            .filter(match parent_id {
                Some(id) => col("parent_id").eq(id),
                None => col("parent_id").is_null(),
            })
            .get()
            .await
            .unwrap_or_default();
        let mut folders: Vec<MediaFolder> = rows.iter().map(|JsonRow(row)| folder(row)).collect();
        folders.sort_by_key(|f| f.name.to_lowercase());
        folders
    }

    async fn create_folder(&self, name: String, parent_id: Option<i64>) -> MediaFolder {
        let stamp = now();
        let values = Values::new()
            .set("name", name.clone())
            .set("parent_id", parent_id)
            .set("created_at", stamp.clone())
            .set("updated_at", stamp);
        let id = match self.db() {
            Some(db) => db
                .table(FOLDERS)
                .insert_get_id(values, "id")
                .await
                .unwrap_or(0),
            None => 0,
        };
        MediaFolder {
            id,
            name,
            parent_id,
        }
    }

    async fn update_folder(&self, id: i64, name: String) -> Option<MediaFolder> {
        self.folder(id).await?;
        self.update(FOLDERS, id, Values::new().set("name", name))
            .await;
        self.folder(id).await
    }

    /// Its items and subfolders move to the root, as PHP's `nullOnDelete` keys do.
    fn uses_package_tables(&self) -> bool {
        true
    }

    async fn delete_folder(&self, id: i64) -> bool {
        let Some(db) = self.db() else { return false };
        let to_root = |column: &'static str| Values::new().set(column, None::<i64>);
        // A failed move keeps the folder: deleting it then would hide the failure.
        let moved = db
            .table(MEDIA)
            .filter(col("folder_id").eq(id))
            .update(to_root("folder_id"))
            .await
            .and(
                db.table(FOLDERS)
                    .filter(col("parent_id").eq(id))
                    .update(to_root("parent_id"))
                    .await,
            );
        if let Err(e) = moved {
            tracing::warn!(id, error = %e, "media.folder_move_failed");
            return false;
        }
        db.table(FOLDERS)
            .filter(col("id").eq(id))
            .delete()
            .await
            .is_ok_and(|n| n > 0)
    }
}

#[cfg(test)]
mod tests {
    use laravel::config::database::{ConnectionConfig, Database};
    use laravel::db::DatabaseManager;

    use super::*;
    use crate::server::panel::InMemoryDisk;

    /// A disk that refuses every write.
    struct FullDisk;

    #[async_trait]
    impl Disk for FullDisk {
        async fn put(&self, path: &str, _bytes: Vec<u8>) -> Result<(), crate::error::StorageError> {
            Err(crate::error::StorageError::InvalidPath(path.to_string()))
        }
        async fn get(&self, _path: &str) -> Result<Option<Vec<u8>>, crate::error::StorageError> {
            Ok(None)
        }
    }

    async fn library() -> SqlMediaLibrary {
        let mut config = ConnectionConfig::new("sqlite::memory:");
        config.max_connections = 1;
        let connection = DatabaseManager::new(&Database::default(), ".")
            .connect(config)
            .expect("sqlite");
        for sql in [
            "create table tbtop_media_folders (id integer primary key, name varchar(255) not null, \
             parent_id integer, created_at datetime, updated_at datetime)",
            "create table tbtop_media (id integer primary key, folder_id integer, name varchar(255) not null, \
             disk varchar(255) not null, path varchar(255) not null, mime varchar(100) not null, \
             size integer not null, width integer, height integer, sizes json, alt varchar(255), \
             description text, tags json, created_at datetime, updated_at datetime)",
        ] {
            connection
                .query(sql)
                .statement()
                .await
                .expect("create table");
        }
        SqlMediaLibrary::on(connection).disk("public", Arc::new(InMemoryDisk::new()))
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        bytes
    }

    #[tokio::test]
    async fn an_upload_is_a_row_with_its_file_and_size() {
        let media = library().await;
        let item = media
            .create_item(
                "Cat.PNG".into(),
                "image/png".into(),
                24,
                String::new(),
                None,
            )
            .await;
        media.store_bytes(item.id, png(640, 480)).await;

        let stored = media.get(item.id).await.expect("stored");
        assert_eq!(
            (stored.name.as_str(), stored.width, stored.height),
            ("Cat.PNG", Some(640), Some(480))
        );
        assert!(
            stored.url.starts_with("/storage/tbtop-media/") && stored.url.ends_with(".png"),
            "{}",
            stored.url
        );
        assert_eq!(media.get_bytes(item.id).await, Some(png(640, 480)));
    }

    #[tokio::test]
    async fn storing_reports_a_disk_that_refuses_the_file() {
        let media = library().await.disk("public", Arc::new(FullDisk));
        let item = media
            .create_item("a.png".into(), "image/png".into(), 24, String::new(), None)
            .await;
        assert!(!media.store_bytes(item.id, png(1, 1)).await);
        assert!(!media.store_bytes(999, png(1, 1)).await, "no row");
    }

    #[tokio::test]
    async fn a_row_on_another_disk_gets_no_url_and_no_bytes() {
        let media = library().await;
        let item = media
            .create_item("a.png".into(), "image/png".into(), 24, String::new(), None)
            .await;
        media.store_bytes(item.id, png(1, 1)).await;
        media
            .update(MEDIA, item.id, Values::new().set("disk", "s3"))
            .await;

        assert_eq!(media.get(item.id).await.expect("row").url, "");
        assert_eq!(media.get_bytes(item.id).await, None);
        assert!(
            !media.store_bytes(item.id, png(2, 2)).await,
            "not this library's file"
        );

        // A replacement lands on this library's disk and the row follows it.
        let replaced = media
            .replace_item(item.id, "b.png".into(), "image/png".into(), png(3, 3))
            .await
            .expect("replaced");
        assert!(replaced.url.starts_with("/storage/"), "{}", replaced.url);
        assert_eq!(media.get_bytes(item.id).await, Some(png(3, 3)));
    }

    #[tokio::test]
    async fn the_stored_extension_follows_the_type_and_search_is_literal() {
        let media = library().await;
        let item = media
            .create_item(
                "evil.html".into(),
                "image/png".into(),
                1,
                String::new(),
                None,
            )
            .await;
        assert!(item.url.ends_with(".png"), "{}", item.url);
        media
            .create_item(
                "50%_off.png".into(),
                "image/png".into(),
                1,
                String::new(),
                None,
            )
            .await;

        let search = |term: &str| MediaListQuery {
            search: Some(term.into()),
            ..MediaListQuery::default()
        };
        assert_eq!(media.list(&search("%")).await.total, 1);
        assert_eq!(media.list(&search("_")).await.total, 1);
    }

    #[tokio::test]
    async fn the_stored_bytes_set_the_size_and_a_huge_page_is_empty() {
        let media = library().await;
        let item = media
            .create_item(
                "a.txt".into(),
                "text/plain".into(),
                999,
                String::new(),
                None,
            )
            .await;
        media.store_bytes(item.id, b"abc".to_vec()).await;
        assert_eq!(media.get(item.id).await.expect("stored").size, 3);

        let query = MediaListQuery {
            page: usize::MAX,
            per_page: 50,
            sort: "name".into(),
            dir: "asc".into(),
            ..MediaListQuery::default()
        };
        assert!(media.list(&query).await.data.is_empty());
    }

    #[tokio::test]
    async fn items_list_by_folder_and_search_and_a_deleted_folder_moves_them_to_the_root() {
        let media = library().await;
        let folder = media.create_folder("Blog".into(), None).await;
        let child = media.create_folder("2026".into(), Some(folder.id)).await;
        for name in ["one.jpg", "two.jpg"] {
            media
                .create_item(
                    name.into(),
                    "image/jpeg".into(),
                    1,
                    String::new(),
                    Some(folder.id),
                )
                .await;
        }
        media
            .create_item(
                "root.jpg".into(),
                "image/jpeg".into(),
                1,
                String::new(),
                None,
            )
            .await;

        let query = |folder_id, search: Option<&str>| MediaListQuery {
            folder_id,
            search: search.map(str::to_string),
            sort: "name".into(),
            dir: "asc".into(),
            ..MediaListQuery::default()
        };
        let inside = media.list(&query(Some(folder.id), None)).await;
        assert_eq!(inside.total, 2);
        assert_eq!(
            inside
                .data
                .iter()
                .map(|i| i.name.as_str())
                .collect::<Vec<_>>(),
            ["one.jpg", "two.jpg"]
        );
        assert_eq!(inside.folders.len(), 1);
        assert_eq!(
            media.list(&query(Some(folder.id), Some("tw"))).await.total,
            1
        );

        let patch = Map::from_iter([("alt".into(), json!("Alt")), ("tags".into(), json!(["a"]))]);
        let updated = media
            .update_item(inside.data[0].id, &patch)
            .await
            .expect("updated");
        assert_eq!(
            (updated.alt.as_deref(), updated.tags),
            (Some("Alt"), vec!["a".to_string()])
        );

        assert!(media.delete_folder(folder.id).await);
        assert_eq!(media.list(&query(None, None)).await.total, 3);
        assert_eq!(media.list_folders(None).await[0].id, child.id);
        assert!(media.delete_item(updated.id).await);
        assert_eq!(media.get(updated.id).await.map(|i| i.id), None);
    }
}
