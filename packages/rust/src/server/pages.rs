//! Page routes: `GET {page-path}` (Inertia `admin/page`), the panel root redirect and the
//! panel's fallback (Inertia `admin/error`, 404).

use laravel::http::{IntoResponse, Json, Redirect, Response, StatusCode};
use laravel::inertia::Inertia;
use serde_json::{Map, Value, json};

use crate::dsl::PageRegistry;
use crate::error::AdminError;

use super::context::{PanelRequest, PanelUser, ResolvedPage};

/// `GET {page-path}` — the page as Inertia page `admin/page`.
pub(crate) async fn show(page: ResolvedPage, inertia: Inertia) -> Result<Response, AdminError> {
    super::tables::check_tables(&page).await?;
    let mut form_data = Map::new();
    for form in page.registry.forms() {
        let record = super::upload_urls::with_upload_urls(&page, form, form.seeded_record())?;
        form_data.insert(form.name.clone(), Value::Object(record));
    }
    let params: Map<String, Value> = page
        .ctx()
        .params
        .iter()
        .map(|(k, v)| (k.clone(), Value::String(v.clone())))
        .collect();
    let title = super::translate::text(page.page.title());

    let mut props = Map::new();
    props.insert("slug".into(), json!(page.slug));
    props.insert("title".into(), json!(title));
    props.insert("layout".into(), json!(page.page.layout()));
    let mut structure = page.structure.to_value();
    render_async_regions(&mut structure, &page.registry).await?;
    render_stat_values(&mut structure, &page.registry).await?;
    super::translate::translate_tree(&mut structure);
    props.insert("structure".into(), structure);
    props.insert("data".into(), Value::Object(form_data));
    props.insert("params".into(), Value::Object(params));
    props.insert("page".into(), json!({ "title": title, "path": page.slug }));
    props.extend(page.admin().shared_props(page.ctx()).await?);

    let component = page.admin().config.inertia_component.clone();
    Ok(inertia.render(component, props).into_response())
}

/// Awaits the first render of each async live region (`render_async`) into its `initial`:
/// the serialized page is patched, since its form children are serialized when built.
async fn render_async_regions(
    structure: &mut Value,
    registry: &PageRegistry,
) -> Result<(), AdminError> {
    let mut found = Vec::new();
    live_region_pointers(structure, String::new(), &mut found);
    for (pointer, name) in found {
        let Some(region) = registry.live_region(&name) else {
            continue;
        };
        let Some(initial) = region.initial_async().await else {
            continue;
        };
        if let Some(Value::Object(options)) = structure.pointer_mut(&format!("{pointer}/options")) {
            options.insert("initial".into(), Value::Array(initial?));
        }
    }
    Ok(())
}

/// Resolves each stat's `value_fn` into its `value`, as PHP's `Stat` does at render: a stat
/// without params is never fetched by the client, and one with params starts from its
/// defaults' value.
async fn render_stat_values(
    structure: &mut Value,
    registry: &PageRegistry,
) -> Result<(), AdminError> {
    let mut found = Vec::new();
    kind_pointers(structure, "stat", "label", String::new(), &mut found);
    for (pointer, label) in found {
        let Some(stat) = registry.stat(&label) else {
            continue;
        };
        let Some(value) = stat.render_value().await else {
            continue;
        };
        if let Some(Value::Object(options)) = structure.pointer_mut(&format!("{pointer}/options")) {
            options.insert("value".into(), value?);
        }
    }
    Ok(())
}

/// JSON pointers of the nodes of `kind`, with their `options[key]` text.
fn kind_pointers(
    value: &Value,
    kind: &str,
    key: &str,
    pointer: String,
    found: &mut Vec<(String, String)>,
) {
    match value {
        Value::Object(map) => {
            if map.get("kind").and_then(Value::as_str) == Some(kind)
                && let Some(name) = map
                    .get("options")
                    .and_then(|o| o.get(key))
                    .and_then(Value::as_str)
            {
                found.push((pointer.clone(), name.to_string()));
            }
            for (k, child) in map {
                let k = k.replace('~', "~0").replace('/', "~1");
                kind_pointers(child, kind, key, format!("{pointer}/{k}"), found);
            }
        }
        Value::Array(items) => {
            for (i, child) in items.iter().enumerate() {
                kind_pointers(child, kind, key, format!("{pointer}/{i}"), found);
            }
        }
        _ => {}
    }
}

/// JSON pointers (and names) of the `liveRegion` nodes in a serialized page.
fn live_region_pointers(value: &Value, pointer: String, found: &mut Vec<(String, String)>) {
    match value {
        Value::Object(map) => {
            if map.get("kind").and_then(Value::as_str) == Some("liveRegion")
                && let Some(name) = map.get("name").and_then(Value::as_str)
            {
                found.push((pointer.clone(), name.to_string()));
            }
            for (key, child) in map {
                let key = key.replace('~', "~0").replace('/', "~1");
                live_region_pointers(child, format!("{pointer}/{key}"), found);
            }
        }
        Value::Array(items) => {
            for (index, child) in items.iter().enumerate() {
                live_region_pointers(child, format!("{pointer}/{index}"), found);
            }
        }
        _ => {}
    }
}

/// `GET {prefix}` without a root page — the panel's home (the logo link target), else 404.
pub(crate) async fn home(
    PanelUser(req): PanelUser,
    inertia: Inertia,
) -> Result<Response, AdminError> {
    match req.admin.home_href(&req.ctx) {
        Some(home) => Ok(Redirect::to(home).into_response()),
        None => not_found_page(&req, &inertia).await,
    }
}

/// `{prefix}/{any}` (fallback) — the panel's 404 inside its chrome.
pub(crate) async fn fallback(
    PanelUser(req): PanelUser,
    inertia: Inertia,
) -> Result<Response, AdminError> {
    not_found_page(&req, &inertia).await
}

/// Inertia page `admin/error` (404), or JSON `{message}` for JSON clients.
async fn not_found_page(req: &PanelRequest, inertia: &Inertia) -> Result<Response, AdminError> {
    error_page(req, inertia, StatusCode::NOT_FOUND).await
}

/// Inertia page `admin/error` with `status` (`404` or `403`) inside the panel's chrome, or
/// JSON `{message}` for JSON clients.
pub(super) async fn error_page(
    req: &PanelRequest,
    inertia: &Inertia,
    status: StatusCode,
) -> Result<Response, AdminError> {
    let (title, message) = match status {
        StatusCode::FORBIDDEN => ("Forbidden", "You do not have permission to view this page."),
        _ => (
            "Not Found",
            "The page you are looking for could not be found.",
        ),
    };
    let (title, message) = (
        super::translate::text(title),
        super::translate::text(message),
    );
    if req.meta.wants_json {
        return Ok(Json(json!({ "message": title }))
            .into_response()
            .with_status(status));
    }
    let mut props = Map::new();
    props.insert("status".into(), json!(status.as_u16()));
    props.insert("title".into(), json!(title));
    props.insert("message".into(), json!(message));
    props.extend(req.admin.shared_props(&req.ctx).await?);
    Ok(inertia
        .render("admin/error", props)
        .with_status(status)
        .into_response())
}
