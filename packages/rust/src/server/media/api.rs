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

use super::url_import::{self, ImportError, ImportPolicy};
use super::{
    FolderDeletion, MediaFile, MediaLibrary, MediaListQuery, NewMedia, SvgSanitizer, input, mime,
};

/// The panel's media library, for a signed-in user the panel's `media_gate` allows, with
/// the panel's media limits.
pub(crate) struct Media(Arc<dyn MediaLibrary>, Limits);

/// What the panel's media library takes in (`PanelConfig::media_*`).
pub(crate) struct Limits {
    accept: Vec<String>,
    max_size: u64,
    import_hosts: Vec<String>,
    import_timeout: u64,
    svg: Arc<dyn SvgSanitizer>,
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
                    svg: req.admin.svg_sanitizer.clone(),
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

fn folder_not_found() -> AdminError {
    AdminError::not_found("Folder not found.")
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
    respond::json_of(StatusCode::OK, &media.list(&query).await?)
}

/// The uploaded file, size- and type-checked, or the `422` refusing it.
async fn accepted(
    file: &UploadedFile,
    limits: &Limits,
) -> Result<Result<MediaFile, Response>, AdminError> {
    if let Some(refused) = limits.too_large(file.size()) {
        return Ok(Err(refused));
    }
    let name = safe_file_name(file.client_name());
    let bytes = file.bytes().await.map_err(AdminError::internal)?.to_vec();
    Ok(
        match mime::accepted(
            file.content_type(),
            &name,
            bytes,
            &limits.accept,
            &*limits.svg,
        ) {
            Ok((mime, bytes)) => Ok(MediaFile { name, mime, bytes }),
            Err(refused) => Err(respond::message(
                StatusCode::UNPROCESSABLE_ENTITY,
                refused.message(),
            )),
        },
    )
}

pub(crate) async fn upload(
    Media(media, limits): Media,
    Valid(form): Valid<MediaUpload>,
) -> Result<Response, AdminError> {
    input::existing_folder(&*media, "folderId", form.folder_id).await?;
    let file = match accepted(&form.file, &limits).await? {
        Ok(file) => file,
        Err(refused) => return Ok(refused),
    };
    let item = media
        .store(NewMedia {
            file,
            folder_id: form.folder_id,
            alt: None,
        })
        .await?;
    respond::json_of(StatusCode::CREATED, &item)
}

/// PHP `MediaImportController`: downloads the URL with `UrlFetcher`'s guards (public hosts
/// only, pinned DNS, no redirects, `media_import_hosts`, `media_max_size`, the accept list)
/// and stores it like an upload. A refusal, or a file that cannot be stored, is a `422`
/// with PHP's message.
pub(crate) async fn import_url(
    Media(media, limits): Media,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let input = input::import(&*media, &body).await?;
    let Some(url) = url::Url::parse(&input.url)
        .ok()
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
        svg: &*limits.svg,
    };
    let refused = |e: ImportError| respond::message(StatusCode::UNPROCESSABLE_ENTITY, e.message());
    let fetched = match url_import::fetch(&url, &policy).await {
        Ok(fetched) => fetched,
        Err(e) => return Ok(refused(e)),
    };
    let name = input
        .name
        .filter(|n| !n.trim().is_empty())
        .map_or(fetched.name, |n| safe_file_name(&n));
    let stored = media
        .store(NewMedia {
            file: MediaFile {
                name,
                mime: fetched.mime,
                bytes: fetched.bytes,
            },
            folder_id: input.folder_id,
            alt: None,
        })
        .await;
    match stored {
        Ok(item) => respond::json_of(StatusCode::CREATED, &item),
        // PHP answers a file the disk refused as `download_failed`; a database failure is
        // still a 500.
        Err(AdminError::Storage(e)) => {
            tracing::error!(error = %e, "tbtop-admin: imported media could not be stored");
            Ok(refused(ImportError::DownloadFailed))
        }
        Err(e) => Err(e),
    }
}

pub(crate) async fn show(
    Media(media, _): Media,
    Params(route): Params<IdRoute>,
) -> Result<Response, AdminError> {
    let item = media.get(route.id).await?.ok_or_else(not_found)?;
    respond::json_of(StatusCode::OK, &item)
}

pub(crate) async fn download(
    Media(media, _): Media,
    Params(route): Params<IdRoute>,
) -> Result<Response, AdminError> {
    let item = media.get(route.id).await?.ok_or_else(not_found)?;
    let bytes = media.bytes(route.id).await?.ok_or_else(not_found)?;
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
    media.get(route.id).await?.ok_or_else(not_found)?;
    let patch = input::media_patch(&*media, &body).await?;
    let item = media
        .update_item(route.id, patch)
        .await?
        .ok_or_else(not_found)?;
    respond::json_of(StatusCode::OK, &item)
}

pub(crate) async fn replace(
    Media(media, limits): Media,
    Params(route): Params<IdRoute>,
    Valid(form): Valid<MediaReplace>,
) -> Result<Response, AdminError> {
    media.get(route.id).await?.ok_or_else(not_found)?;
    let file = match accepted(&form.file, &limits).await? {
        Ok(file) => file,
        Err(refused) => return Ok(refused),
    };
    let item = media
        .replace_item(route.id, file)
        .await?
        .ok_or_else(not_found)?;
    respond::json_of(StatusCode::OK, &item)
}

pub(crate) async fn destroy(
    Media(media, _): Media,
    Params(route): Params<IdRoute>,
) -> Result<NoContent, AdminError> {
    if media.delete_item(route.id).await? {
        Ok(NoContent)
    } else {
        Err(not_found())
    }
}

/// Every folder, ordered by name (PHP `MediaFolderController::index`).
pub(crate) async fn folders(Media(media, _): Media) -> Result<Response, AdminError> {
    respond::json_of(StatusCode::OK, &media.folders().await?)
}

pub(crate) async fn create_folder(
    Media(media, _): Media,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let (name, parent_id) = input::new_folder(&*media, &body).await?;
    let folder = media.create_folder(name, parent_id).await?;
    respond::json_of(StatusCode::CREATED, &folder)
}

pub(crate) async fn update_folder(
    Media(media, _): Media,
    Params(route): Params<IdRoute>,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    media.folder(route.id).await?.ok_or_else(folder_not_found)?;
    let patch = input::folder_patch(&*media, route.id, &body).await?;
    let folder = media
        .update_folder(route.id, patch)
        .await?
        .ok_or_else(folder_not_found)?;
    respond::json_of(StatusCode::OK, &folder)
}

/// An empty folder is deleted; one with items or subfolders is a `409`, as in PHP.
pub(crate) async fn destroy_folder(
    Media(media, _): Media,
    Params(route): Params<IdRoute>,
) -> Result<Response, AdminError> {
    match media.delete_folder(route.id).await? {
        FolderDeletion::Deleted => Ok(NoContent.into_response()),
        FolderDeletion::NotFound => Err(folder_not_found()),
        FolderDeletion::NotEmpty => Ok(respond::message(
            StatusCode::CONFLICT,
            crate::server::translate::text("The folder is not empty."),
        )),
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
