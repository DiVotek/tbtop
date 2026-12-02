//! The header bell (`{prefix}/api/notifications/*`, `tbtop.{panel}.notifications.*`).

use std::sync::Arc;

use laravel::http::{IntoResponse, Json, NoContent, Response};
use laravel::routing::Params;
use serde::Deserialize;
use serde_json::json;

use crate::error::AdminError;

use super::context::{PanelRequest, PanelUser};
use super::panel::NotificationStore;

#[derive(Deserialize)]
pub(crate) struct NotificationRoute {
    notification: String,
}

fn store(req: &PanelRequest) -> Result<Arc<dyn NotificationStore>, AdminError> {
    req.admin
        .notifications
        .clone()
        .ok_or_else(|| AdminError::not_found("Notifications are not enabled."))
}

/// `GET /api/notifications` — `{data, unreadCount}`.
pub(crate) async fn index(PanelUser(req): PanelUser) -> Result<Response, AdminError> {
    let items = store(&req)?.list(req.user()).await;
    let unread = items.iter().filter(|n| !n.read).count();
    let data = serde_json::to_value(&items).map_err(AdminError::internal)?;
    Ok(Json(json!({ "data": data, "unreadCount": unread })).into_response())
}

/// `POST /api/notifications/{notification}/read`.
pub(crate) async fn mark_read(
    PanelUser(req): PanelUser,
    Params(route): Params<NotificationRoute>,
) -> Result<NoContent, AdminError> {
    store(&req)?
        .mark_read(req.user(), Some(&route.notification))
        .await;
    Ok(NoContent)
}

/// `DELETE /api/notifications/{notification}`.
pub(crate) async fn destroy(
    PanelUser(req): PanelUser,
    Params(route): Params<NotificationRoute>,
) -> Result<NoContent, AdminError> {
    store(&req)?.delete(req.user(), &route.notification).await;
    Ok(NoContent)
}

/// `DELETE /api/notifications`.
pub(crate) async fn clear(PanelUser(req): PanelUser) -> Result<NoContent, AdminError> {
    store(&req)?.clear(req.user()).await;
    Ok(NoContent)
}
