//! Storage for `upload` fields: the [`Disk`] trait and its in-memory implementation.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::StorageError;

/// A stored upload as the client receives it (`{path, url}`); `url` is the public disk URL,
/// or a short-lived signed view URL for a private field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredFile {
    pub path: String,
    pub url: String,
}

/// Storage abstraction for `upload` fields.
///
/// `path` arguments are relative paths the panel built itself (`{directory}/{name}`);
/// implementations must still refuse absolute paths and `..` segments.
#[async_trait]
pub trait Disk: Send + Sync {
    /// Stores `bytes` at `path`, replacing any file there.
    async fn put(&self, path: &str, bytes: Vec<u8>) -> Result<(), StorageError>;

    /// The file at `path`, or `None` when there is none.
    async fn get(&self, path: &str) -> Result<Option<Vec<u8>>, StorageError>;

    /// Deletes the file at `path`; a missing file is not an error.
    async fn delete(&self, path: &str) -> Result<(), StorageError>;

    /// The public URL of a file on a public disk (`/storage/{path}` by default).
    fn url(&self, path: &str) -> String {
        format!("/storage/{path}")
    }
}

/// Rejects absolute paths, `..`, and empty segments.
pub fn ensure_relative_path(path: &str) -> Result<(), StorageError> {
    let valid = !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && path
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..");
    if valid {
        Ok(())
    } else {
        Err(StorageError::InvalidPath(path.to_string()))
    }
}

/// In-memory [`Disk`] for tests and prototypes.
#[derive(Debug, Clone, Default)]
pub struct InMemoryDisk {
    files: Arc<RwLock<HashMap<String, Vec<u8>>>>,
}

impl InMemoryDisk {
    pub fn new() -> Self {
        Self::default()
    }

    /// The paths of every stored file, sorted.
    pub fn paths(&self) -> Vec<String> {
        let mut paths: Vec<String> = self
            .files
            .read()
            .expect("disk lock")
            .keys()
            .cloned()
            .collect();
        paths.sort();
        paths
    }
}

#[async_trait]
impl Disk for InMemoryDisk {
    async fn put(&self, path: &str, bytes: Vec<u8>) -> Result<(), StorageError> {
        ensure_relative_path(path)?;
        self.files
            .write()
            .expect("disk lock")
            .insert(path.to_string(), bytes);
        Ok(())
    }

    async fn get(&self, path: &str) -> Result<Option<Vec<u8>>, StorageError> {
        ensure_relative_path(path)?;
        Ok(self.files.read().expect("disk lock").get(path).cloned())
    }

    async fn delete(&self, path: &str) -> Result<(), StorageError> {
        ensure_relative_path(path)?;
        self.files.write().expect("disk lock").remove(path);
        Ok(())
    }
}

/// A [`Disk`] on one of the application's Laravel for Rust storage disks
/// (`laravel::storage::disk(name)`), the way PHP's upload fields store through `Storage`.
///
/// `StorageDisk::public()` stores on the `public` disk (`storage/app/public`), whose files
/// Laravel serves at `/storage`.
#[derive(Debug, Clone)]
#[must_use]
pub struct StorageDisk {
    name: String,
    url_prefix: String,
}

impl StorageDisk {
    /// The disk registered as `name`; public URLs are `/storage/{path}`.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            url_prefix: "/storage".into(),
        }
    }

    /// The `public` disk.
    pub fn public() -> Self {
        Self::new("public")
    }

    /// Where the disk is mounted over HTTP (`/storage` by default), for its public URLs.
    pub fn url_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.url_prefix = prefix.into().trim_end_matches('/').to_string();
        self
    }

    fn disk(&self) -> Result<laravel::storage::Disk, StorageError> {
        laravel::storage::disk(&self.name).map_err(|err| StorageError::Backend(err.into()))
    }
}

#[async_trait]
impl Disk for StorageDisk {
    async fn put(&self, path: &str, bytes: Vec<u8>) -> Result<(), StorageError> {
        ensure_relative_path(path)?;
        self.disk()?
            .put(path, bytes)
            .await
            .map_err(|err| StorageError::Backend(err.into()))
    }

    async fn get(&self, path: &str) -> Result<Option<Vec<u8>>, StorageError> {
        ensure_relative_path(path)?;
        match self.disk()?.get(path).await {
            Ok(bytes) => Ok(Some(bytes.to_vec())),
            Err(err) if err.is::<laravel::storage::NotFound>() => Ok(None),
            Err(err) => Err(StorageError::Backend(err.into())),
        }
    }

    async fn delete(&self, path: &str) -> Result<(), StorageError> {
        ensure_relative_path(path)?;
        self.disk()?
            .delete(path)
            .await
            .map_err(|err| StorageError::Backend(err.into()))
    }

    fn url(&self, path: &str) -> String {
        format!("{}/{path}", self.url_prefix)
    }
}
