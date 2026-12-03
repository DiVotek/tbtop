use image::DynamicImage;
use image::codecs::png::PngEncoder;
use laravel::config::database::{ConnectionConfig, Database};
use laravel::db::DatabaseManager;

use super::*;
use crate::error::StorageError;
use crate::server::panel::InMemoryDisk;

// The migration the provider adds, run here on the test connection.
#[allow(clippy::duplicate_mod)]
#[path = "../../../database/migrations/2026_01_01_000001_create_tbtop_media_tables.rs"]
mod migration;

/// A disk whose writes, deletes, or both fail; reads go to the inner disk.
#[derive(Clone, Default)]
struct FlakyDisk {
    inner: InMemoryDisk,
    refuse_put: bool,
    refuse_delete: bool,
}

#[async_trait]
impl Disk for FlakyDisk {
    async fn put(&self, path: &str, bytes: Vec<u8>) -> Result<(), StorageError> {
        if self.refuse_put {
            return Err(StorageError::InvalidPath(path.to_string()));
        }
        self.inner.put(path, bytes).await
    }
    async fn get(&self, path: &str) -> Result<Option<Vec<u8>>, StorageError> {
        self.inner.get(path).await
    }
    async fn delete(&self, path: &str) -> Result<(), StorageError> {
        if self.refuse_delete {
            return Err(StorageError::InvalidPath(path.to_string()));
        }
        self.inner.delete(path).await
    }
}

async fn connection() -> AnyConnection {
    let mut config = ConnectionConfig::new("sqlite::memory:");
    config.max_connections = 1;
    let connection = DatabaseManager::new(&Database::default(), ".")
        .connect(config)
        .expect("sqlite");
    connection
        .transaction(async |tx| migration::migrate(tx).await)
        .await
        .expect("migrate");
    connection
}

async fn library_on(disk: InMemoryDisk) -> SqlMediaLibrary {
    SqlMediaLibrary::on(connection().await).disk("public", Arc::new(disk))
}

async fn library() -> SqlMediaLibrary {
    library_on(InMemoryDisk::new()).await
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    DynamicImage::new_rgb8(width, height)
        .write_with_encoder(PngEncoder::new(&mut out))
        .expect("png");
    out
}

fn upload(name: &str, mime: &str, bytes: Vec<u8>) -> NewMedia {
    NewMedia {
        file: MediaFile {
            name: name.into(),
            mime: mime.into(),
            bytes,
        },
        folder_id: None,
        alt: None,
    }
}

fn path_of(url: &str) -> &str {
    url.strip_prefix("/storage/").expect("a /storage URL")
}

async fn has(disk: &InMemoryDisk, url: &str) -> bool {
    disk.get(path_of(url)).await.expect("read").is_some()
}

async fn count(media: &SqlMediaLibrary) -> i64 {
    media
        .db()
        .unwrap()
        .table(MEDIA)
        .count()
        .await
        .expect("count") as i64
}

#[tokio::test]
async fn an_image_is_stored_with_its_size_and_variants() {
    let disk = InMemoryDisk::new();
    let media = library_on(disk.clone()).await;
    let item = media
        .store(upload("Cat.PNG", "image/png", png(1200, 600)))
        .await
        .expect("stored");

    assert_eq!(
        (item.name.as_str(), item.width, item.height, item.size),
        (
            "Cat.PNG",
            Some(1200),
            Some(600),
            png(1200, 600).len() as u64
        )
    );
    assert!(
        item.url.starts_with("/storage/tbtop-media/") && item.url.ends_with(".png"),
        "{}",
        item.url
    );
    assert_eq!(item.sizes.keys().collect::<Vec<_>>(), ["thumb", "sm", "md"]);
    let thumb = &item.sizes["thumb"];
    assert_eq!(
        (thumb.width, thumb.height, thumb.mime.as_str()),
        (320, 160, "image/webp")
    );
    assert_eq!(thumb.url, item.url.replace(".png", "-thumb.webp"));
    assert!(has(&disk, &thumb.url).await);
    assert!(item.created_at.ends_with("+00:00"), "{}", item.created_at);
    assert_eq!(media.bytes(item.id).await.unwrap(), Some(png(1200, 600)));
}

#[tokio::test]
async fn a_file_that_is_not_an_image_has_no_variants() {
    let media = library()
        .await
        .profiles([("og", ConversionProfile::fit(10, 10))]);
    let item = media
        .store(upload("a.pdf", "application/pdf", b"%PDF-1.7".to_vec()))
        .await
        .expect("stored");
    assert!(item.sizes.is_empty());
    assert_eq!((item.width, item.height), (None, None));
}

#[tokio::test]
async fn a_refused_write_leaves_no_row_and_a_failed_insert_leaves_no_file() {
    let flaky = FlakyDisk {
        refuse_put: true,
        ..FlakyDisk::default()
    };
    let media = SqlMediaLibrary::on(connection().await).disk("public", Arc::new(flaky));
    let refused = media.store(upload("a.png", "image/png", png(8, 8))).await;
    assert!(matches!(refused, Err(AdminError::Storage(_))));
    assert_eq!(count(&media).await, 0);

    let disk = InMemoryDisk::new();
    let media = library_on(disk.clone()).await;
    media
        .db()
        .unwrap()
        .query("drop table tbtop_media")
        .statement()
        .await
        .unwrap();
    let failed = media.store(upload("a.png", "image/png", png(800, 8))).await;
    assert!(matches!(failed, Err(AdminError::Driver(_))));
    let listed = media.list(&MediaListQuery::default()).await;
    assert!(
        listed.is_err(),
        "a broken table is an error, not an empty page"
    );
    // Neither the original nor its variants stay behind.
    assert_eq!(disk.paths(), Vec::<String>::new());
}

#[tokio::test]
async fn a_replace_drops_the_old_files_only_once_the_row_points_at_the_new_ones() {
    let disk = InMemoryDisk::new();
    let media = library_on(disk.clone()).await;
    let old = media
        .store(upload("a.png", "image/png", png(700, 700)))
        .await
        .unwrap();
    let old_thumb = old.sizes["thumb"].url.clone();

    let new = media
        .replace_item(
            old.id,
            MediaFile {
                name: "b.png".into(),
                mime: "image/png".into(),
                bytes: png(50, 40),
            },
        )
        .await
        .unwrap()
        .expect("replaced");
    assert_eq!(
        (new.name.as_str(), new.width, new.height),
        ("b.png", Some(50), Some(40))
    );
    assert_ne!(new.url, old.url);
    assert!(has(&disk, &new.url).await);
    assert!(!has(&disk, &old.url).await, "old original deleted");
    assert!(!has(&disk, &old_thumb).await, "old variant deleted");
    assert_eq!(new.sizes.keys().collect::<Vec<_>>(), ["thumb"]);

    let missing = MediaFile {
        name: "c.png".into(),
        mime: "image/png".into(),
        bytes: png(1, 1),
    };
    assert!(media.replace_item(999, missing).await.unwrap().is_none());
}

#[tokio::test]
async fn deleting_an_item_deletes_its_files_after_the_row() {
    let disk = InMemoryDisk::new();
    let media = library_on(disk.clone()).await;
    let item = media
        .store(upload("a.png", "image/png", png(400, 400)))
        .await
        .unwrap();
    assert!(media.delete_item(item.id).await.unwrap());
    assert!(!has(&disk, &item.url).await);
    assert!(!has(&disk, &item.sizes["thumb"].url).await);
    assert!(media.get(item.id).await.unwrap().is_none());
    assert!(!media.delete_item(item.id).await.unwrap(), "already gone");

    let stuck = FlakyDisk {
        refuse_delete: true,
        ..FlakyDisk::default()
    };
    let media = SqlMediaLibrary::on(connection().await).disk("public", Arc::new(stuck));
    let item = media
        .store(upload("a.txt", "text/plain", b"abc".to_vec()))
        .await
        .unwrap();
    // A file the disk will not delete stays behind; the row never points at a lost file.
    assert!(media.delete_item(item.id).await.unwrap());
    assert!(media.get(item.id).await.unwrap().is_none());
}

#[tokio::test]
async fn a_row_reads_its_files_from_the_disk_it_names() {
    let archive = InMemoryDisk::new();
    let media = library()
        .await
        .read_disk("archive", Arc::new(archive.clone()));
    let item = media
        .store(upload("a.txt", "text/plain", b"abc".to_vec()))
        .await
        .unwrap();
    let path = path_of(&item.url).to_string();
    archive.put(&path, b"old".to_vec()).await.unwrap();
    media
        .update(MEDIA, item.id, Values::new().set("disk", "archive"))
        .await
        .unwrap();
    assert_eq!(media.bytes(item.id).await.unwrap(), Some(b"old".to_vec()));
    assert!(media.delete_item(item.id).await.unwrap());
    assert_eq!(
        archive.get(&path).await.unwrap(),
        None,
        "deleted on its own disk"
    );

    let item = media
        .store(upload("b.txt", "text/plain", b"abc".to_vec()))
        .await
        .unwrap();
    media
        .update(MEDIA, item.id, Values::new().set("disk", "s3"))
        .await
        .unwrap();
    let unknown = media.get(item.id).await.unwrap().expect("row");
    assert_eq!(unknown.url, "");
    assert_eq!(media.bytes(item.id).await.unwrap(), None);
}

#[tokio::test]
async fn the_stored_extension_follows_the_type_and_search_is_literal() {
    let media = library().await;
    let item = media
        .store(upload("evil.html", "image/png", png(1, 1)))
        .await
        .unwrap();
    assert!(item.url.ends_with(".png"), "{}", item.url);
    media
        .store(upload("50%_off.png", "image/png", png(1, 1)))
        .await
        .unwrap();

    let search = |term: &str| MediaListQuery {
        search: Some(term.into()),
        ..MediaListQuery::default()
    };
    assert_eq!(media.list(&search("%")).await.unwrap().total, 1);
    assert_eq!(media.list(&search("_")).await.unwrap().total, 1);
    let huge = MediaListQuery {
        page: usize::MAX,
        ..MediaListQuery::default()
    };
    assert!(media.list(&huge).await.unwrap().data.is_empty());
}

#[tokio::test]
async fn folders_list_all_and_only_an_empty_folder_is_deleted() {
    let media = library().await;
    let blog = media.create_folder("Blog".into(), None).await.unwrap();
    let year = media
        .create_folder("2026".into(), Some(blog.id))
        .await
        .unwrap();
    let mut photo = upload("one.jpg", "image/jpeg", b"x".to_vec());
    photo.folder_id = Some(year.id);
    let item = media.store(photo).await.unwrap();

    let names: Vec<_> = media
        .folders()
        .await
        .unwrap()
        .into_iter()
        .map(|f| f.name)
        .collect();
    assert_eq!(names, ["2026", "Blog"]);
    let inside = MediaListQuery {
        folder_id: Some(blog.id),
        ..MediaListQuery::default()
    };
    assert_eq!(
        media.list(&inside).await.unwrap().folders,
        std::slice::from_ref(&year)
    );

    assert_eq!(
        media.delete_folder(blog.id).await.unwrap(),
        FolderDeletion::NotEmpty
    );
    assert_eq!(
        media.delete_folder(year.id).await.unwrap(),
        FolderDeletion::NotEmpty
    );
    let patch = MediaPatch {
        folder_id: Some(None),
        alt: Some(Some("Alt".into())),
        tags: Some(vec!["a".into()]),
        ..MediaPatch::default()
    };
    let moved = media.update_item(item.id, patch).await.unwrap().unwrap();
    assert_eq!(
        (moved.folder_id, moved.alt.as_deref(), moved.tags),
        (None, Some("Alt"), vec!["a".to_string()])
    );
    assert_eq!(
        media.delete_folder(year.id).await.unwrap(),
        FolderDeletion::Deleted
    );
    assert_eq!(
        media.delete_folder(year.id).await.unwrap(),
        FolderDeletion::NotFound
    );

    let renamed = media
        .update_folder(
            blog.id,
            FolderPatch {
                name: Some("News".into()),
                parent_id: None,
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!((renamed.name.as_str(), renamed.parent_id), ("News", None));
}

#[tokio::test]
async fn queries_on_the_handle_join_its_transaction() {
    let media = library().await;
    let db = media.db().unwrap();
    let rolled_back = db
        .transaction(async |_tx| {
            db.table(FOLDERS)
                .insert(Values::new().set("name", "Temp"))
                .await?;
            assert_eq!(db.table(FOLDERS).count().await?, 1, "seen inside");
            Err::<(), _>(laravel::Error::msg("roll back"))
        })
        .await;
    assert!(rolled_back.is_err());
    assert!(
        media.folders().await.unwrap().is_empty(),
        "the insert rolled back"
    );
}
