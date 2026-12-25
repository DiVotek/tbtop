//! `POST …/uploads/{tbtopField}` (multipart `file`) and the signed private viewer
//! `GET …/uploads/{tbtopField}/view?path=…&expires=…&signature=…`.

use laravel::http::{HeaderValue, IntoResponse, Response, StatusCode, UploadedFile, header};
use laravel::routing::Params;
use laravel::validation::Valid;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::dsl::{FieldBuilder, IntoNode, PageRegistry};
use crate::error::AdminError;

use super::context::ResolvedPage;
use super::media::mime;
use super::panel::{Disk, StoredFile, ensure_relative_path};
use super::query::QueryParams;
use super::respond;

#[derive(Deserialize)]
pub(crate) struct UploadRoute {
    #[serde(rename = "tbtopField")]
    field: String,
}

/// The multipart form an upload sends.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct UploadForm {
    #[validate(required)]
    pub file: UploadedFile,
}

/// The signed viewer's query string.
#[derive(Debug, Deserialize)]
pub(crate) struct ViewQuery {
    #[serde(default)]
    path: String,
    expires: Option<String>,
    signature: Option<String>,
}

/// Upload field storage settings (PHP `UploadFieldConfig`).
pub(crate) struct UploadConfig {
    pub directory: String,
    pub private: bool,
    /// The field's `accept` patterns (a comma-separated string or a list); empty allows any
    /// type but active markup.
    pub accept: Vec<String>,
    pub max_size: u64,
}

/// PHP `UploadFieldConfig::DEFAULT_MAX_SIZE`.
const DEFAULT_MAX_SIZE: u64 = 5 * 1024 * 1024;

pub(crate) fn upload_config(registry: &PageRegistry, field_name: &str) -> Option<UploadConfig> {
    let field = registry
        .field(field_name)
        .filter(|f| f.kind() == "upload")?;
    Some(config_of(field))
}

/// An upload field's settings, from its own options.
pub(crate) fn config_of(field: &FieldBuilder) -> UploadConfig {
    let options = field.clone().into_node().options;
    let directory = options
        .get("directory")
        .and_then(Value::as_str)
        .map(|d| d.trim_matches('/').to_string())
        .filter(|d| ensure_relative_path(d).is_ok())
        .unwrap_or_else(|| "uploads".into());
    let private = options.get("visibility").and_then(Value::as_str) == Some("private");
    let accept = match options.get("accept") {
        Some(Value::String(list)) => list
            .split(',')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(String::from)
            .collect(),
        Some(Value::Array(list)) => list
            .iter()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect(),
        _ => Vec::new(),
    };
    let max_size = options
        .get("maxSize")
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_MAX_SIZE);
    UploadConfig {
        directory,
        private,
        accept,
        max_size,
    }
}

/// Stores the file under the field's directory with a random name and answers
/// `{data: {path, url}}`; a private field gets a signed viewer URL.
pub(crate) async fn store(
    Params(route): Params<UploadRoute>,
    page: ResolvedPage,
    Valid(form): Valid<UploadForm>,
) -> Result<Response, AdminError> {
    let Some(config) = upload_config(&page.registry, &route.field) else {
        return Ok(respond::message(
            StatusCode::NOT_FOUND,
            format!(
                "Upload field \"{}\" is not defined on this page.",
                route.field
            ),
        ));
    };
    let Some(disk) = page.admin().disk.as_deref() else {
        tracing::warn!("upload without a Disk: call TabletopAdmin::disk()");
        return Ok(respond::message(
            StatusCode::NOT_FOUND,
            "Uploads are not enabled.",
        ));
    };
    let file = form.file;
    if file.size() > config.max_size {
        let detail = format!(
            "The file field must not be greater than {} kilobytes.",
            config.max_size / 1024
        );
        return Ok(respond::invalid("file", &detail, &detail));
    }
    let bytes = file.bytes().await.map_err(AdminError::internal)?.to_vec();
    let upload = Upload {
        field: &route.field,
        config: &config,
        announced: file.content_type(),
        name: file.client_name(),
    };
    match store_bytes(&page, disk, &upload, bytes).await? {
        Ok(stored) => respond::json_of(StatusCode::OK, &json!({ "data": stored })),
        Err(refused) => Ok(respond::message(StatusCode::UNPROCESSABLE_ENTITY, refused)),
    }
}

/// A file to store for an upload field: its field, settings, announced type and name.
pub(crate) struct Upload<'a> {
    pub field: &'a str,
    pub config: &'a UploadConfig,
    pub announced: Option<&'a str>,
    pub name: &'a str,
}

/// Stores `bytes` for `upload` under the field's directory with a random name: the stored
/// file, or why its type was refused. Shared by the upload endpoint and MCP `{url}` files.
pub(crate) async fn store_bytes(
    page: &ResolvedPage,
    disk: &dyn Disk,
    upload: &Upload<'_>,
    bytes: Vec<u8>,
) -> Result<Result<StoredFile, String>, AdminError> {
    let config = upload.config;
    // PHP `UploadFieldConfig::assertMime` + `UploadStorer`: active markup never, other types
    // by the field's accept list, an SVG only once its scripts are stripped. The stored
    // extension comes from the allowed type, never from the client's file name.
    let (mime, bytes) = match mime::accepted(
        upload.announced,
        upload.name,
        bytes,
        &config.accept,
        &*page.admin().svg_sanitizer,
    ) {
        Ok(accepted) => accepted,
        Err(mime::Refused::InvalidSvg) => {
            return Ok(Err(mime::Refused::InvalidSvg.message().to_string()));
        }
        Err(mime::Refused::NotAllowed) => {
            let announced = upload
                .announced
                .map(mime::from_header)
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| "application/octet-stream".into());
            return Ok(Err(format!("File type {announced} is not allowed.")));
        }
    };
    let ext = format!(".{}", mime::extension(&mime, upload.name));
    let path = format!(
        "{}/{}{ext}",
        config.directory,
        uuid::Uuid::new_v4().simple()
    );
    disk.put(&path, bytes).await?;
    let url = file_url(page, disk, upload.field, config, &path)?;
    Ok(Ok(StoredFile { path, url }))
}

/// The URL a stored file is shown at: the disk's public URL, or for a private field a
/// signed URL to the page's viewer route.
pub(crate) fn file_url(
    page: &ResolvedPage,
    disk: &dyn Disk,
    field: &str,
    config: &UploadConfig,
    path: &str,
) -> Result<String, AdminError> {
    if !config.private {
        return Ok(disk.url(path));
    }
    let signer = page.req.signer.as_ref().ok_or_else(|| {
        AdminError::internal_message("private uploads need an application key to sign their URLs")
    })?;
    let view = page
        .admin()
        .url(&format!("{}/uploads/{field}/view", page.slug));
    Ok(signer.sign_upload_view(&view, path))
}

/// Streams a private file behind a signed URL, inside the field's own directory only.
pub(crate) async fn view(
    Params(route): Params<UploadRoute>,
    QueryParams(query): QueryParams<ViewQuery>,
    page: ResolvedPage,
) -> Result<Response, AdminError> {
    let forbidden = || AdminError::forbidden("This action is unauthorized.");
    let Some(config) = upload_config(&page.registry, &route.field).filter(|c| c.private) else {
        return Err(AdminError::not_found("Not Found"));
    };
    let signer = page.req.signer.as_ref().ok_or_else(forbidden)?;
    let url_path = page.req.meta.path.trim_end_matches('/');
    let path = query.path.as_str();
    if let Err(err) = signer.verify_upload_view(
        url_path,
        path,
        query.expires.as_deref(),
        query.signature.as_deref(),
    ) {
        tracing::debug!(%err, path, "refused upload view");
        return Err(forbidden());
    }
    let in_zone = path
        .strip_prefix(&format!("{}/", config.directory))
        .is_some_and(|rest| !rest.is_empty())
        && ensure_relative_path(path).is_ok();
    if !in_zone {
        return Err(forbidden());
    }
    let disk = page
        .admin()
        .disk
        .as_deref()
        .ok_or_else(|| AdminError::not_found("Not Found"))?;
    let bytes = disk
        .get(path)
        .await?
        .ok_or_else(|| AdminError::not_found("File not found."))?;
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let content_type = HeaderValue::from_str(mime.essence_str()).map_err(AdminError::internal)?;
    let headers = [
        (header::CONTENT_TYPE, content_type),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
    ];
    Ok((headers, bytes).into_response())
}
