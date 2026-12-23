//! The media API's request bodies, validated with PHP's rules (`MediaController::update`,
//! `MediaFolderController`, `MediaImportController`).

use std::collections::HashSet;

use serde_json::{Map, Value};

use super::{FolderPatch, MediaLibrary, MediaPatch};
use crate::dsl::rules::IntoRules;
use crate::error::AdminError;
use crate::validation::{ValidationErrors, Validator, humanize};

/// The validated values of `rules`' keys that the body sent.
async fn validated(
    body: &Map<String, Value>,
    rules: &[(&str, &str)],
) -> Result<Map<String, Value>, AdminError> {
    let entries: Vec<(String, Vec<_>)> = rules
        .iter()
        .map(|(key, rule)| ((*key).to_string(), (*rule).into_rules(key)))
        .collect();
    Ok(Validator::new().validate(body, &entries).await?)
}

fn invalid(key: &str, message: String) -> AdminError {
    AdminError::Validation(ValidationErrors::from([(key.to_string(), vec![message])]))
}

/// PHP's `exists:tbtop_media_folders,id` on `key`.
pub(super) async fn existing_folder(
    media: &dyn MediaLibrary,
    key: &str,
    id: Option<i64>,
) -> Result<(), AdminError> {
    match id {
        Some(id) if media.folder(id).await?.is_none() => Err(invalid(
            key,
            format!("The selected {} is invalid.", humanize(key)),
        )),
        _ => Ok(()),
    }
}

/// A key the body sent: `Some(None)` for `null`.
fn nullable<T>(
    data: &Map<String, Value>,
    key: &str,
    read: impl Fn(&Value) -> Option<T>,
) -> Option<Option<T>> {
    data.get(key)
        .map(|v| if v.is_null() { None } else { read(v) })
}

/// An id the `integer` rule passed: a JSON number or a numeric string (`"5"`, from a form).
fn int(v: &Value) -> Option<i64> {
    match v {
        Value::String(s) => s.trim().parse().ok(),
        other => other.as_i64(),
    }
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

pub(super) async fn media_patch(
    media: &dyn MediaLibrary,
    body: &Map<String, Value>,
) -> Result<MediaPatch, AdminError> {
    let data = validated(
        body,
        &[
            ("name", "sometimes|string|max:255"),
            ("alt", "sometimes|nullable|string|max:500"),
            ("description", "sometimes|nullable|string|max:2000"),
            ("tags", "sometimes|nullable|array|max:30"),
            ("tags.*", "string|max:50"),
            ("folderId", "sometimes|nullable|integer"),
        ],
    )
    .await?;
    let folder_id = nullable(&data, "folderId", int);
    existing_folder(media, "folderId", folder_id.flatten()).await?;
    let tags = nullable(&data, "tags", |v| {
        v.as_array().map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
    });
    Ok(MediaPatch {
        name: data.get("name").and_then(text),
        alt: nullable(&data, "alt", text),
        description: nullable(&data, "description", text),
        // PHP stores a `null` tag list as `null`; it reads back as no tags.
        tags: tags.map(Option::unwrap_or_default),
        folder_id,
    })
}

pub(super) async fn new_folder(
    media: &dyn MediaLibrary,
    body: &Map<String, Value>,
) -> Result<(String, Option<i64>), AdminError> {
    let data = validated(
        body,
        &[
            ("name", "required|string|max:255"),
            ("parentId", "nullable|integer"),
        ],
    )
    .await?;
    let parent_id = data.get("parentId").and_then(int);
    existing_folder(media, "parentId", parent_id).await?;
    let name = data.get("name").and_then(text).unwrap_or_default();
    Ok((name, parent_id))
}

pub(super) async fn folder_patch(
    media: &dyn MediaLibrary,
    id: i64,
    body: &Map<String, Value>,
) -> Result<FolderPatch, AdminError> {
    let data = validated(
        body,
        &[
            ("name", "sometimes|string|max:255"),
            ("parentId", "sometimes|nullable|integer"),
        ],
    )
    .await?;
    let parent_id = nullable(&data, "parentId", int);
    if let Some(Some(parent)) = parent_id {
        existing_folder(media, "parentId", Some(parent)).await?;
        not_own_ancestor(media, id, parent).await?;
    }
    Ok(FolderPatch {
        name: data.get("name").and_then(text),
        parent_id,
    })
}

/// Moving a folder under itself or one of its descendants would detach the subtree from
/// the root in a parent cycle no listing could reach.
async fn not_own_ancestor(
    media: &dyn MediaLibrary,
    id: i64,
    parent: i64,
) -> Result<(), AdminError> {
    let mut seen = HashSet::new();
    let mut current = Some(parent);
    while let Some(folder) = current.filter(|c| seen.insert(*c)) {
        if folder == id {
            return Err(invalid(
                "parentId",
                crate::server::translate::text(
                    "The folder cannot be moved into itself or one of its subfolders.",
                ),
            ));
        }
        current = media.folder(folder).await?.and_then(|f| f.parent_id);
    }
    Ok(())
}

/// `POST /api/media/import-url`'s body.
pub(super) struct Import {
    pub url: String,
    pub name: Option<String>,
    pub folder_id: Option<i64>,
}

pub(super) async fn import(
    media: &dyn MediaLibrary,
    body: &Map<String, Value>,
) -> Result<Import, AdminError> {
    let data = validated(
        body,
        &[
            ("url", "required|string"),
            ("name", "nullable|string|max:255"),
            ("folderId", "nullable|integer"),
        ],
    )
    .await?;
    let folder_id = data.get("folderId").and_then(int);
    existing_folder(media, "folderId", folder_id).await?;
    Ok(Import {
        url: data.get("url").and_then(text).unwrap_or_default(),
        name: data.get("name").and_then(text),
        folder_id,
    })
}
