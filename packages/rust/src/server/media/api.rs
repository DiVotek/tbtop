//! The media manager routes (`{prefix}/api/media/*`, `tbtop.{panel}.media.*`).

use std::sync::Arc;

use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::request::Parts;
use laravel::http::{
    HeaderValue, IntoResponse, Json, NoContent, Response, StatusCode, UploadedFile, header,
};
use laravel::routing::Params;
use laravel::validation::Valid;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::error::AdminError;
use crate::server::context::{PanelUser, Rejection};
use crate::server::query::{QueryParams, text};
use crate::server::respond;

use super::url_import::{self, ImportPolicy};
use super::{MediaLibrary, MediaListQuery, mime};

/// The panel's media library, for a signed-in user the panel's `media_gate` allows, with
/// the panel's media limits.
pub(crate) struct Media(Arc<dyn MediaLibrary>, Limits);

/// What the panel's media library takes in (`PanelConfig::media_*`).
pub(crate) struct Limits {
    accept: Vec<String>,
    max_size: u64,
    import_hosts: Vec<String>,
    import_timeout: u64,
}

impl Limits {
    /// PHP's `max:{kilobytes}` validation failure on `file` (`422`), when `size` is over.
    fn too_large(&self, size: u64) -> Option<Response> {
        (size > self.max_size).then(|| {
            let detail = format!(
                "The file field must not be greater than {} kilobytes.",
                self.max_size / 1024
            );
            respond::invalid("file", &detail, &detail)
        })
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Media {
    type Rejection = Rejection;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Rejection> {
        let PanelUser(req) = PanelUser::from_request_parts(parts, state).await?;
        if let Some(ref gate) = req.admin.config.media_gate
            && !req.ctx.allows(gate, &[])
        {
            return Err(AdminError::forbidden("This action is unauthorized.").into());
        }
        match req.admin.media.clone() {
            Some(media) => {
                let config = &req.admin.config;
                let limits = Limits {
                    accept: config.media_accept.clone(),
                    max_size: config.media_max_size,
                    import_hosts: config.media_import_hosts.clone(),
                    import_timeout: config.media_import_timeout,
                };
                Ok(Self(media, limits))
            }
            None => {
                tracing::warn!("media request without a MediaLibrary: call TabletopAdmin::media()");
                Err(AdminError::not_found("Media library is not enabled.").into())
            }
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct IdRoute {
    id: i64,
}

/// `GET /api/media` query: `folder` (empty = root), `search`, `sort`, `dir`, `page`, `perPage`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ListQuery {
    #[serde(default, deserialize_with = "text::opt_number")]
    folder: Option<i64>,
    search: Option<String>,
    sort: Option<String>,
    dir: Option<crate::dsl::SortDir>,
    #[serde(default, deserialize_with = "text::opt_number")]
    page: Option<usize>,
    #[serde(default, deserialize_with = "text::opt_number")]
    per_page: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct FolderQuery {
    #[serde(default, deserialize_with = "text::opt_number")]
    parent: Option<i64>,
}

#[laravel::input]
#[validate(anyone)]
pub(crate) struct MediaUpload {
    #[validate(required)]
    pub file: UploadedFile,
    #[serde(rename = "folderId")]
    pub folder_id: Option<i64>,
}

#[laravel::input]
#[validate(anyone)]
pub(crate) struct MediaReplace {
    #[validate(required)]
    pub file: UploadedFile,
}

fn not_found() -> AdminError {
    AdminError::not_found("Media not found.")
}

/// PHP's `422` for a type `MimePolicy` refuses (`admin.media.errors.mime_not_allowed`).
fn not_allowed() -> Response {
    respond::message(
        StatusCode::UNPROCESSABLE_ENTITY,
        "This file type is not allowed.",
    )
}

fn folder_not_found() -> AdminError {
    AdminError::not_found("Folder not found.")
}

/// An id sent as a number or as text.
fn int_field(body: &Map<String, Value>, key: &str) -> Option<i64> {
    body.get(key).and_then(|v| match v {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    })
}

fn name_field(body: &Map<String, Value>) -> String {
    body.get("name")
        .and_then(Value::as_str)
        .unwrap_or("Untitled")
        .to_string()
}

pub(crate) async fn index(
    Media(media, _): Media,
    QueryParams(q): QueryParams<ListQuery>,
) -> Result<Response, AdminError> {
    let query = MediaListQuery {
        folder_id: q.folder,
        search: q.search,
        sort: q.sort.unwrap_or_else(|| "created_at".into()),
        dir: q.dir.unwrap_or(crate::dsl::SortDir::Desc).as_str().into(),
        page: q.page.unwrap_or(1),
        per_page: q.per_page.unwrap_or(24).clamp(1, 200),
    };
    respond::json_of(StatusCode::OK, &media.list(&query).await)
}

pub(crate) async fn upload(
    Media(media, limits): Media,
    Valid(form): Valid<MediaUpload>,
) -> Result<Response, AdminError> {
    if let Some(refused) = limits.too_large(form.file.size()) {
        return Ok(refused);
    }
    let name = safe_file_name(form.file.client_name());
    let bytes = form
        .file
        .bytes()
        .await
        .map_err(AdminError::internal)?
        .to_vec();
    let Some(content_type) = mime::checked(form.file.content_type(), &name, &bytes, &limits.accept)
    else {
        return Ok(not_allowed());
    };
    store_new(&*media, name, content_type, bytes, form.folder_id).await
}

/// Creates the item and stores its bytes (`201` with the item as stored).
async fn store_new(
    media: &dyn MediaLibrary,
    name: String,
    content_type: String,
    bytes: Vec<u8>,
    folder_id: Option<i64>,
) -> Result<Response, AdminError> {
    let url = format!("/storage/media/{name}");
    let size = bytes.len() as u64;
    let item = media
        .create_item(name, content_type, size, url, folder_id)
        .await;
    if item.id == 0 {
        return Err(AdminError::internal_message(
            "The upload could not be stored.",
        ));
    }
    if !media.store_bytes(item.id, bytes).await {
        // No row without its file: the client would show an upload with a dead URL.
        media.delete_item(item.id).await;
        return Err(AdminError::internal_message(
            "The upload could not be stored.",
        ));
    }
    // Storing may add what the bytes tell (an image's size).
    let item = media.get(item.id).await.unwrap_or(item);
    respond::json_of(StatusCode::CREATED, &item)
}

/// PHP `MediaImportController`: downloads the URL with `UrlFetcher`'s guards (public hosts
/// only, pinned DNS, no redirects, `media_import_hosts`, `media_max_size`, the accept list)
/// and stores it like an upload. A refusal is a `422` with PHP's message.
pub(crate) async fn import_url(
    Media(media, limits): Media,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let Some(url) = body
        .get("url")
        .and_then(Value::as_str)
        .and_then(|u| url::Url::parse(u).ok())
        .filter(|u| matches!(u.scheme(), "http" | "https"))
    else {
        return Ok(respond::invalid(
            "url",
            "Invalid URL.",
            "Must be a valid http(s) URL.",
        ));
    };
    let policy = ImportPolicy {
        accept: &limits.accept,
        max_size: limits.max_size,
        allowed_hosts: &limits.import_hosts,
        timeout_seconds: limits.import_timeout,
    };
    let fetched = match url_import::fetch(&url, &policy).await {
        Ok(fetched) => fetched,
        Err(refused) => {
            return Ok(respond::message(
                StatusCode::UNPROCESSABLE_ENTITY,
                refused.message(),
            ));
        }
    };
    let name = body
        .get("name")
        .and_then(Value::as_str)
        .filter(|n| !n.trim().is_empty())
        .map_or(fetched.name, safe_file_name);
    store_new(
        &*media,
        name,
        fetched.mime,
        fetched.bytes,
        int_field(&body, "folderId"),
    )
    .await
}

pub(crate) async fn show(
    Media(media, _): Media,
    Params(route): Params<IdRoute>,
) -> Result<Response, AdminError> {
    let item = media.get(route.id).await.ok_or_else(not_found)?;
    respond::json_of(StatusCode::OK, &item)
}

pub(crate) async fn download(
    Media(media, _): Media,
    Params(route): Params<IdRoute>,
) -> Result<Response, AdminError> {
    let item = media.get(route.id).await.ok_or_else(not_found)?;
    let bytes = media.get_bytes(route.id).await.ok_or_else(not_found)?;
    let value = |v: &str| HeaderValue::from_str(v).map_err(AdminError::internal);
    let headers = [
        (header::CONTENT_TYPE, value(&item.mime)?),
        (
            header::CONTENT_DISPOSITION,
            value(&crate::server::export::attachment(&item.name))?,
        ),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
    ];
    Ok((headers, bytes).into_response())
}

pub(crate) async fn update(
    Media(media, _): Media,
    Params(route): Params<IdRoute>,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let item = media
        .update_item(route.id, &body)
        .await
        .ok_or_else(not_found)?;
    respond::json_of(StatusCode::OK, &item)
}

pub(crate) async fn replace(
    Media(media, limits): Media,
    Params(route): Params<IdRoute>,
    Valid(form): Valid<MediaReplace>,
) -> Result<Response, AdminError> {
    if let Some(refused) = limits.too_large(form.file.size()) {
        return Ok(refused);
    }
    let name = safe_file_name(form.file.client_name());
    let bytes = form
        .file
        .bytes()
        .await
        .map_err(AdminError::internal)?
        .to_vec();
    let Some(content_type) = mime::checked(form.file.content_type(), &name, &bytes, &limits.accept)
    else {
        return Ok(not_allowed());
    };
    let item = media
        .replace_item(route.id, name, content_type, bytes)
        .await
        .ok_or_else(not_found)?;
    respond::json_of(StatusCode::OK, &item)
}

pub(crate) async fn destroy(
    Media(media, _): Media,
    Params(route): Params<IdRoute>,
) -> Result<NoContent, AdminError> {
    if media.delete_item(route.id).await {
        Ok(NoContent)
    } else {
        Err(not_found())
    }
}

pub(crate) async fn folders(
    Media(media, _): Media,
    QueryParams(q): QueryParams<FolderQuery>,
) -> Result<Response, AdminError> {
    respond::json_of(StatusCode::OK, &media.list_folders(q.parent).await)
}

pub(crate) async fn create_folder(
    Media(media, _): Media,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let parent_id = int_field(&body, "parentId").or_else(|| int_field(&body, "parent_id"));
    let folder = media.create_folder(name_field(&body), parent_id).await;
    if folder.id == 0 {
        return Err(AdminError::internal_message(
            "The folder could not be created.",
        ));
    }
    respond::json_of(StatusCode::CREATED, &folder)
}

pub(crate) async fn update_folder(
    Media(media, _): Media,
    Params(route): Params<IdRoute>,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let folder = media
        .update_folder(route.id, name_field(&body))
        .await
        .ok_or_else(folder_not_found)?;
    respond::json_of(StatusCode::OK, &folder)
}

pub(crate) async fn destroy_folder(
    Media(media, _): Media,
    Params(route): Params<IdRoute>,
) -> Result<NoContent, AdminError> {
    if media.delete_folder(route.id).await {
        Ok(NoContent)
    } else {
        Err(folder_not_found())
    }
}

/// A display-safe file name: path separators and control characters replaced.
fn safe_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '"' | '<' | '>') {
                '_'
            } else {
                c
            }
        })
        .take(200)
        .collect();
    match cleaned.trim_matches('.') {
        "" => "file".to_string(),
        _ => cleaned,
    }
}
