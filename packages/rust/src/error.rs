//! Structured error types for Tabletop handlers, pages, and drivers.

use laravel::http::{IntoResponse, Response, StatusCode};
use serde_json::json;

use crate::validation::ValidationErrors;

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Error returned by a [`QueryDriver`](crate::server::QueryDriver) backend.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DriverError {
    /// The table source (database table, collection, API resource) does not exist.
    #[error("unknown table source `{0}`")]
    UnknownSource(String),

    /// The addressed record does not exist (maps to `404`).
    #[error("record {id} not found in `{source_name}`")]
    RecordNotFound { source_name: String, id: String },

    /// The driver cannot run this query (an unsupported clause, column, or aggregate).
    #[error("unsupported query: {0}")]
    Unsupported(String),

    /// The backend itself failed (connection lost, SQL error, …).
    #[error(transparent)]
    Backend(BoxError),
}

impl DriverError {
    /// Wraps a backend error (e.g. `sqlx::Error`, `rusqlite::Error`).
    pub fn backend(err: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(err))
    }

    /// A backend failure described only by a message.
    pub fn backend_message(msg: impl Into<String>) -> Self {
        Self::Backend(Box::new(std::io::Error::other(msg.into())))
    }

    pub fn record_not_found(source: impl Into<String>, id: impl ToString) -> Self {
        Self::RecordNotFound {
            source_name: source.into(),
            id: id.to_string(),
        }
    }
}

/// Error returned by storage backends ([`Disk`](crate::server::Disk)).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StorageError {
    /// The path is not a valid relative path (absolute, `..`, empty).
    #[error("invalid storage path `{0}`")]
    InvalidPath(String),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error(transparent)]
    Backend(BoxError),
}

/// Structured error returned by async pages, form/action handlers, and drivers.
///
/// Mapped to HTTP status codes by [`AdminError::status_code`]:
/// - [`AdminError::Validation`] → `422 Unprocessable Entity`
/// - [`AdminError::NotFound`] → `404 Not Found`
/// - [`AdminError::Forbidden`] → `403 Forbidden`
/// - [`AdminError::Unauthenticated`] → `401 Unauthorized`
/// - [`AdminError::BadRequest`] → `400 Bad Request`
/// - [`AdminError::Unprocessable`] → `422 Unprocessable Entity` (a well-formed request
///   naming something that doesn't exist, such as an unknown table tab)
/// - [`AdminError::Driver`] → `404` for a missing record, otherwise `500`
/// - [`AdminError::Internal`] → `500 Internal Server Error`
///
/// A `500`'s message is never sent to the client (it is logged instead), so internals
/// such as SQL errors don't leak.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum AdminError {
    #[error("validation failed")]
    Validation(ValidationErrors),

    #[error("{0}")]
    NotFound(String),

    #[error("{0}")]
    Forbidden(String),

    #[error("{0}")]
    Unauthenticated(String),

    #[error("{0}")]
    BadRequest(String),

    #[error("{0}")]
    Unprocessable(String),

    #[error(transparent)]
    Driver(#[from] DriverError),

    #[error(transparent)]
    Storage(#[from] StorageError),

    /// An error raised by Laravel for Rust (auth guard, session, hashing, …). It keeps the
    /// framework's status code.
    #[error("{0}")]
    Framework(laravel::Error),

    #[error(transparent)]
    Internal(BoxError),
}

impl From<laravel::Error> for AdminError {
    fn from(err: laravel::Error) -> Self {
        Self::Framework(err)
    }
}

impl AdminError {
    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::NotFound(msg.into())
    }

    pub fn forbidden(msg: impl Into<String>) -> Self {
        Self::Forbidden(msg.into())
    }

    pub fn bad_request(msg: impl Into<String>) -> Self {
        Self::BadRequest(msg.into())
    }

    /// A well-formed request the server cannot act on (`422` with `{message}`).
    pub fn unprocessable(msg: impl Into<String>) -> Self {
        Self::Unprocessable(msg.into())
    }

    /// Our own bug or an infrastructure failure: answers `500`, message logged only.
    pub fn internal(err: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Internal(Box::new(err))
    }

    /// Like [`AdminError::internal`], for a failure described only by a message.
    pub fn internal_message(msg: impl Into<String>) -> Self {
        Self::Internal(Box::new(std::io::Error::other(msg.into())))
    }

    /// The client sent a payload that does not deserialize into the expected shape (`400`).
    pub fn invalid_payload(err: &serde_json::Error) -> Self {
        Self::BadRequest(format!("Invalid payload: {err}"))
    }

    pub fn status_code(&self) -> u16 {
        match self {
            Self::Validation(_) => 422,
            Self::NotFound(_) | Self::Driver(DriverError::RecordNotFound { .. }) => 404,
            Self::Forbidden(_) => 403,
            Self::Unauthenticated(_) => 401,
            Self::BadRequest(_) => 400,
            Self::Unprocessable(_) => 422,
            Self::Framework(err) => err.status().as_u16(),
            Self::Driver(_) | Self::Storage(_) | Self::Internal(_) => 500,
        }
    }

    /// The JSON body sent to the client (`{message}` / `{message, errors}`).
    ///
    /// Server errors are logged here and answered with a generic message.
    pub fn to_body(&self) -> serde_json::Value {
        match self {
            Self::Validation(errors) => {
                json!({ "message": "The given data was invalid.", "errors": errors })
            }
            Self::Driver(DriverError::RecordNotFound { .. }) => {
                json!({ "message": "Record not found." })
            }
            Self::NotFound(msg)
            | Self::Forbidden(msg)
            | Self::Unauthenticated(msg)
            | Self::BadRequest(msg)
            | Self::Unprocessable(msg) => json!({ "message": msg }),
            Self::Framework(err) if err.status().as_u16() < 500 => {
                json!({ "message": err.to_string() })
            }
            Self::Framework(_) | Self::Driver(_) | Self::Storage(_) | Self::Internal(_) => {
                tracing::error!(error = %self, "tbtop-admin request failed");
                json!({ "message": "Server Error" })
            }
        }
    }
}

impl From<ValidationErrors> for AdminError {
    fn from(errors: ValidationErrors) -> Self {
        Self::Validation(errors)
    }
}

/// `?` on a `serde_json` error deserializes **client input** (typed callback data, …):
/// a malformed or mistyped payload is the client's fault (`400`). An I/O failure while
/// reading is ours (`500`). Serializing our own values must not go through this impl —
/// map those failures with [`AdminError::internal`].
impl From<serde_json::Error> for AdminError {
    fn from(err: serde_json::Error) -> Self {
        if err.is_io() {
            Self::internal(err)
        } else {
            Self::invalid_payload(&err)
        }
    }
}

impl IntoResponse for AdminError {
    fn into_response(self) -> Response {
        let status =
            StatusCode::from_u16(self.status_code()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        (status, laravel::http::Json(self.to_body())).into_response()
    }
}
