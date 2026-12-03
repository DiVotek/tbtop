//! `POST …/uploads/{tbtopField}` (multipart `file`) and the signed private viewer
//! `GET …/uploads/{tbtopField}/view?path=…&expires=…&signature=…`.

use laravel::http::{HeaderValue, IntoResponse, Response, StatusCode, UploadedFile, header};
use laravel::routing::Params;
use laravel::validation::Valid;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::dsl::{IntoNode, PageRegistry};
use crate::error::AdminError;

use super::context::ResolvedPage;
use super::panel::{StoredFile, ensure_relative_path};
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
struct UploadConfig {
    directory: String,
    private: bool,
}

fn upload_config(registry: &PageRegistry, field_name: &str) -> Option<UploadConfig> {
    let field = registry
        .field(field_name)
        .filter(|f| f.kind() == "upload")
        .cloned()?;
    let options = field.into_node().options;
    let directory = options
        .get("directory")
        .and_then(Value::as_str)
        .map(|d| d.trim_matches('/').to_string())
        .filter(|d| ensure_relative_path(d).is_ok())
        .unwrap_or_else(|| "uploads".into());
    let private = options.get("visibility").and_then(Value::as_str) == Some("private");
    Some(UploadConfig { directory, private })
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
    let mut bytes = file.bytes().await.map_err(AdminError::internal)?.to_vec();
    // Never trust the client's name for the stored path: random stem, sanitized extension.
    let mut ext = std::path::Path::new(file.client_name())
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| e.chars().all(|c| c.is_ascii_alphanumeric()) && e.len() <= 10)
        .map(|e| format!(".{}", e.to_ascii_lowercase()))
        .unwrap_or_default();
    // An SVG is stored only once its scripts are stripped (PHP `UploadStorer`).
    if crate::server::media::svg::looks_like_svg(&bytes, file.client_name()) {
        let Some(clean) = page.admin().svg_sanitizer.sanitize(&bytes) else {
            return Ok(respond::message(
                StatusCode::UNPROCESSABLE_ENTITY,
                "This file is corrupted or is not a valid SVG.",
            ));
        };
        bytes = clean;
        ext = ".svg".into();
    }
    let path = format!(
        "{}/{}{ext}",
        config.directory,
        uuid::Uuid::new_v4().simple()
    );
    disk.put(&path, bytes).await?;
    let url = if config.private {
        let signer = page.req.signer.as_ref().ok_or_else(|| {
            AdminError::internal_message(
                "private uploads need an application key to sign their URLs",
            )
        })?;
        let view = page
            .admin()
            .url(&format!("{}/uploads/{}/view", page.slug, route.field));
        signer.sign_upload_view(&view, &path)
    } else {
        disk.url(&path)
    };
    respond::json_of(StatusCode::OK, &json!({ "data": StoredFile { path, url } }))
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
