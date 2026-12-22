//! Small response helpers shared by the endpoint modules.

use laravel::http::{IntoResponse, Json, Response, StatusCode};
use serde::Serialize;
use serde_json::json;

use crate::error::AdminError;

/// `{message}` with `status`.
pub(crate) fn message(status: StatusCode, message: impl Into<String>) -> Response {
    let message: String = message.into();
    Json(json!({ "message": message }))
        .into_response()
        .with_status(status)
}

/// `{message, errors: {field: [message]}}` with `422`, for a missing or invalid input.
pub(crate) fn invalid(field: &str, message: &str, detail: &str) -> Response {
    Json(json!({ "message": message, "errors": { field: [detail] } }))
        .into_response()
        .with_status(StatusCode::UNPROCESSABLE_ENTITY)
}

/// `value` as JSON with `status`; a serialization failure is our bug (`500`).
pub(crate) fn json_of(status: StatusCode, value: &impl Serialize) -> Result<Response, AdminError> {
    let value = serde_json::to_value(value).map_err(AdminError::internal)?;
    Ok(Json(value).into_response().with_status(status))
}
