//! `POST {prefix}/locale` and `POST {prefix}/logout`.

use laravel::http::{IntoResponse, Json, Redirect, Response, StatusCode};
use laravel::inertia::{self, Inertia};
use laravel::session::Session;
use serde_json::{Map, Value, json};

use crate::error::AdminError;

use super::admin::LOCALE_SESSION_KEY;
use super::context::PanelRequest;

/// Remembers a supported UI locale in the session and redirects back.
pub(crate) async fn locale(
    req: PanelRequest,
    session: Session,
    inertia: Inertia,
    Json(body): Json<Map<String, Value>>,
) -> Response {
    let locale = body
        .get("locale")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !req.admin.config.locales.iter().any(|l| l == locale) {
        if req.meta.wants_json {
            return Json(json!({
                "message": "Unsupported locale.",
                "errors": { "locale": ["Unsupported locale."] },
            }))
            .into_response()
            .with_status(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let errors: inertia::ValidationErrors =
            [("locale", "Unsupported locale.")].into_iter().collect();
        inertia.with_errors(errors);
        return Redirect::to(req.back()).into_response();
    }
    session.put(LOCALE_SESSION_KEY, locale);
    Redirect::to(req.back()).into_response()
}

/// Signs the panel guard out, runs the host's `on_logout` hook and redirects to the panel.
pub(crate) async fn logout(req: PanelRequest) -> Result<Response, AdminError> {
    if let Some(auth) = &req.auth {
        auth.logout().await?;
    }
    req.admin.logged_out(req.user());
    Ok(Redirect::to(req.admin.config.prefix.clone()).into_response())
}
