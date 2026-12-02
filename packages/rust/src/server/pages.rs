//! Page routes: `GET {page-path}` (Inertia `admin/page`), the panel root redirect and the
//! panel's fallback (Inertia `admin/error`, 404).

use laravel::http::{IntoResponse, Json, Redirect, Response, StatusCode};
use laravel::inertia::Inertia;
use serde_json::{Map, Value, json};

use crate::error::AdminError;

use super::context::{PanelRequest, PanelUser, ResolvedPage};

/// `GET {page-path}` — the page as Inertia page `admin/page`.
pub(crate) async fn show(page: ResolvedPage, inertia: Inertia) -> Result<Response, AdminError> {
    let form_data: Map<String, Value> = page
        .registry
        .forms()
        .map(|form| (form.name.clone(), Value::Object(form.record.clone())))
        .collect();
    let params: Map<String, Value> = page
        .ctx()
        .params
        .iter()
        .map(|(k, v)| (k.clone(), Value::String(v.clone())))
        .collect();
    let title = page.page.title();

    let mut props = Map::new();
    props.insert("slug".into(), json!(page.slug));
    props.insert("title".into(), json!(title));
    props.insert("layout".into(), json!(page.page.layout()));
    props.insert("structure".into(), page.structure.to_value());
    props.insert("data".into(), Value::Object(form_data));
    props.insert("params".into(), Value::Object(params));
    props.insert("page".into(), json!({ "title": title, "path": page.slug }));
    props.extend(page.admin().shared_props(page.ctx())?);

    let component = page.admin().config.inertia_component.clone();
    Ok(inertia.render(component, props).into_response())
}

/// `GET {prefix}` without a root page — the panel's home (the logo link target), else 404.
pub(crate) async fn home(
    PanelUser(req): PanelUser,
    inertia: Inertia,
) -> Result<Response, AdminError> {
    match req.admin.home_href(&req.ctx) {
        Some(home) => Ok(Redirect::to(home).into_response()),
        None => not_found_page(&req, &inertia),
    }
}

/// `{prefix}/{any}` (fallback) — the panel's 404 inside its chrome.
pub(crate) async fn fallback(
    PanelUser(req): PanelUser,
    inertia: Inertia,
) -> Result<Response, AdminError> {
    not_found_page(&req, &inertia)
}

/// Inertia page `admin/error` (404), or JSON `{message}` for JSON clients.
fn not_found_page(req: &PanelRequest, inertia: &Inertia) -> Result<Response, AdminError> {
    if req.meta.wants_json {
        return Ok(Json(json!({ "message": "Not Found" }))
            .into_response()
            .with_status(StatusCode::NOT_FOUND));
    }
    let mut props = Map::new();
    props.insert("status".into(), json!(404));
    props.insert("title".into(), json!("Not Found"));
    props.insert(
        "message".into(),
        json!("The page you are looking for could not be found."),
    );
    props.extend(req.admin.shared_props(&req.ctx)?);
    Ok(inertia
        .render("admin/error", props)
        .with_status(StatusCode::NOT_FOUND)
        .into_response())
}
