use std::collections::HashMap;
use std::path::{Component, Path};
use std::str::FromStr;

use laravel::container::{Inject, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::http::header::HeaderName;
use laravel::http::{HeaderMap, HeaderValue, Request, Response, StatusCode};
use serde_json::Value;

use crate::server::{AdminBody, AdminRequest, AdminResponse, TabletopAdmin};

/// Explicit Laravel for Rust [`ServiceProvider`] for Tabletop Admin.
///
/// Register it in your application's `Application::configure()` via `.with_providers(...)`:
///
/// ```no_run
/// use laravel::Application;
/// use tbtop_admin::{PanelConfig, TabletopAdmin, TabletopServiceProvider};
///
/// let admin = TabletopAdmin::new(PanelConfig::new("admin", "/admin"));
///
/// let _app = Application::configure()
///     .with_providers(move |providers| {
///         providers.add(TabletopServiceProvider::new(admin));
///     });
/// ```
///
/// Following Laravel for Rust's package rules, this provider registers the
/// `TabletopAdmin` singleton and its panel routes, while authentication guards
/// remain owned by the host application (`with_auth`).
/// Holds one or more [`TabletopAdmin`] panels registered in a Laravel for Rust application.
#[derive(Clone)]
pub struct PanelRegistry {
    panels: Vec<TabletopAdmin>,
}

impl PanelRegistry {
    pub fn new(panels: Vec<TabletopAdmin>) -> Self {
        Self { panels }
    }

    /// Finds the panel whose prefix is the longest match for `path`.
    pub fn match_panel(&self, path: &str) -> Option<&TabletopAdmin> {
        let mut best: Option<(usize, &TabletopAdmin)> = None;
        for panel in &self.panels {
            let prefix = panel.prefix().trim_end_matches('/');
            let matched = if prefix.is_empty() {
                true
            } else {
                path == prefix || path.starts_with(&format!("{prefix}/"))
            };
            if matched && best.map(|(len, _)| prefix.len() >= len).unwrap_or(true) {
                best = Some((prefix.len(), panel));
            }
        }
        best.map(|(_, p)| p)
    }
}

pub struct TabletopServiceProvider {
    panels: Vec<TabletopAdmin>,
}

impl TabletopServiceProvider {
    /// Registers a single admin panel.
    pub fn new(admin: TabletopAdmin) -> Self {
        Self {
            panels: vec![admin],
        }
    }

    /// Registers multiple admin panels (e.g. `/admin` and `/billing`) on one app.
    pub fn panels(panels: impl IntoIterator<Item = TabletopAdmin>) -> Self {
        Self {
            panels: panels.into_iter().collect(),
        }
    }

    /// Appends another admin panel to this provider.
    pub fn with_panel(mut self, admin: TabletopAdmin) -> Self {
        self.panels.push(admin);
        self
    }
}

impl ServiceProvider for TabletopServiceProvider {
    fn register(&self, app: &mut Registrar) {
        let registry = PanelRegistry::new(self.panels.clone());
        let first_panel = self.panels.first().cloned();
        let prefixes: Vec<String> = self
            .panels
            .iter()
            .map(|p| p.prefix().trim_end_matches('/').to_string())
            .collect();

        if let Some(admin) = first_panel {
            app.singleton(move |_container| {
                let admin = admin.clone();
                async move { Ok(admin) }
            });
        }

        app.singleton(move |_container| {
            let registry = registry.clone();
            async move { Ok(registry) }
        });

        app.routing().web(move |route| {
            for prefix in &prefixes {
                let root = if prefix.is_empty() {
                    "/".to_string()
                } else {
                    prefix.clone()
                };
                let wildcard = if prefix.is_empty() {
                    "/{*rest}".to_string()
                } else {
                    format!("{prefix}/{{*rest}}")
                };

                route.any(&root, dispatch_panel);
                route.any(&wildcard, dispatch_panel);
            }
        });
    }
}

async fn dispatch_panel(registry: Inject<PanelRegistry>, request: Request) -> Response {
    let admin_req = from_laravel_request(&request);
    match registry.match_panel(&admin_req.path) {
        Some(admin) => into_laravel_response(admin.handle(admin_req).await),
        None => into_laravel_response(AdminResponse::json(
            404,
            serde_json::json!({ "message": "Admin panel not found." }),
        )),
    }
}

fn from_laravel_request(request: &Request) -> AdminRequest {
    let uri = request.uri();
    let path = request.path().to_string();

    let mut query = HashMap::new();
    if let Some(qs) = uri.query() {
        for (k, v) in url::form_urlencoded::parse(qs.as_bytes()) {
            query.insert(k.into_owned(), v.into_owned());
        }
    }

    let mut headers = HashMap::new();
    for name in [
        "x-inertia",
        "x-inertia-version",
        "x-inertia-partial-data",
        "x-inertia-partial-component",
        "x-requested-with",
        "accept",
        "accept-language",
        "content-type",
        "authorization",
        "cookie",
        "referer",
        "origin",
        "user-agent",
        "x-tbtop-user",
    ] {
        if let Some(val) = request.header(name) {
            headers.insert(name.to_string(), val.to_string());
        }
    }

    let raw_body = request
        .content()
        .filter(|b| !b.is_empty())
        .map(|b| b.to_vec());

    let body: Option<Value> = raw_body
        .as_deref()
        .and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok());

    let method = request.method().as_str().to_string();

    AdminRequest {
        method,
        path,
        query,
        headers,
        body,
        raw_body,
        user: None,
    }
}

fn into_laravel_response(res: AdminResponse) -> Response {
    let status = StatusCode::from_u16(res.status).unwrap_or(StatusCode::OK);
    let mut header_map = HeaderMap::new();
    for (k, v) in res.headers {
        if let (Ok(name), Ok(val)) = (HeaderName::from_str(&k), HeaderValue::from_str(&v)) {
            header_map.insert(name, val);
        }
    }
    match res.body {
        AdminBody::Json(val) => {
            let body = serde_json::to_string(&val).unwrap_or_else(|_| "{}".into());
            Response::new((status, header_map, body))
        }
        AdminBody::Text(text) => Response::new((status, header_map, text)),
        AdminBody::Bytes(bytes) => Response::new((status, header_map, bytes)),
    }
}

/// Serves built Vite assets under `url_prefix` (e.g. `"/build/"`) from `build_dir`
/// with path-traversal protection and immutable cache headers.
pub fn serve_vite_asset(
    build_dir: impl AsRef<Path>,
    url_prefix: &str,
    request: &Request,
) -> Response {
    let rel = request
        .path()
        .strip_prefix(url_prefix)
        .unwrap_or("")
        .trim_start_matches('/');
    let rel_path = Path::new(rel);
    if rel.is_empty()
        || rel_path.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Response::new((StatusCode::NOT_FOUND, "Not found"));
    }

    let full = build_dir.as_ref().join(rel_path);
    match std::fs::read(&full) {
        Ok(bytes) => {
            let ct = match full.extension().and_then(|e| e.to_str()) {
                Some("js" | "mjs") => "application/javascript; charset=utf-8",
                Some("css") => "text/css; charset=utf-8",
                Some("json" | "map") => "application/json; charset=utf-8",
                Some("svg") => "image/svg+xml",
                Some("png") => "image/png",
                Some("jpg" | "jpeg") => "image/jpeg",
                Some("webp") => "image/webp",
                Some("woff2") => "font/woff2",
                Some("woff") => "font/woff",
                _ => "application/octet-stream",
            };
            let mut headers = HeaderMap::new();
            headers.insert(
                HeaderName::from_static("content-type"),
                HeaderValue::from_static(ct),
            );
            headers.insert(
                HeaderName::from_static("cache-control"),
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            );
            Response::new((StatusCode::OK, headers, bytes))
        }
        Err(_) => Response::new((StatusCode::NOT_FOUND, "Not found")),
    }
}
