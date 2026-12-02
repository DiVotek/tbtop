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
}
