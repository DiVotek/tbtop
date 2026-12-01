//! Structured error type for Tabletop handlers, pages, and drivers.

use crate::validation::ValidationErrors;

/// Structured error returned by async pages, form/action handlers, and drivers.
///
/// Mapped automatically to HTTP status codes by [`crate::server::TabletopAdmin`]:
/// - [`AdminError::Validation`] → `422 Unprocessable Entity`
/// - [`AdminError::NotFound`] → `404 Not Found`
/// - [`AdminError::Forbidden`] → `403 Forbidden`
/// - [`AdminError::BadRequest`] → `400 Bad Request`
/// - [`AdminError::Internal`] → `500 Internal Server Error`
#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    #[error("validation failed")]
    Validation(ValidationErrors),

    #[error("{0}")]
    NotFound(String),

    #[error("{0}")]
    Forbidden(String),

    #[error("{0}")]
    BadRequest(String),

    #[error(transparent)]
    Internal(#[from] Box<dyn std::error::Error + Send + Sync>),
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

    pub fn internal(err: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Internal(Box::new(err))
    }

    pub fn status_code(&self) -> u16 {
        match self {
            Self::Validation(_) => 422,
            Self::NotFound(_) => 404,
            Self::Forbidden(_) => 403,
            Self::BadRequest(_) => 400,
            Self::Internal(_) => 500,
        }
    }
}

impl From<ValidationErrors> for AdminError {
    fn from(errors: ValidationErrors) -> Self {
        Self::Validation(errors)
    }
}

impl From<String> for AdminError {
    fn from(msg: String) -> Self {
        Self::Internal(Box::new(std::io::Error::other(msg)))
    }
}

impl From<&str> for AdminError {
    fn from(msg: &str) -> Self {
        Self::Internal(Box::new(std::io::Error::other(msg.to_string())))
    }
}

impl From<serde_json::Error> for AdminError {
    fn from(err: serde_json::Error) -> Self {
        Self::BadRequest(format!("Invalid payload: {err}"))
    }
}
