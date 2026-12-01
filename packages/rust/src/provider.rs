use std::collections::HashMap;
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
pub struct TabletopServiceProvider {
    admin: TabletopAdmin,
}

impl TabletopServiceProvider {
    pub fn new(admin: TabletopAdmin) -> Self {
        Self { admin }
    }
}

impl ServiceProvider for TabletopServiceProvider {
    fn register(&self, app: &mut Registrar) {
        let admin = self.admin.clone();
        let prefix = admin.prefix().trim_end_matches('/').to_string();

        app.singleton(move |_container| {
            let admin = admin.clone();
            async move { Ok(admin) }
        });

        app.routing().web(move |route| {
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

            route.any(&root, dispatch_admin);
            route.any(&wildcard, dispatch_admin);
        });
    }
}

async fn dispatch_admin(admin: Inject<TabletopAdmin>, request: Request) -> Response {
    let admin_req = from_laravel_request(&request);
    let admin_res = admin.handle(admin_req).await;
    into_laravel_response(admin_res)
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
        "accept",
        "content-type",
        "authorization",
        "cookie",
        "x-tbtop-user",
    ] {
        if let Some(val) = request.header(name) {
            headers.insert(name.to_string(), val.to_string());
        }
    }

    let body: Option<Value> = request
        .content()
        .filter(|b| !b.is_empty())
        .and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok());

    let method = request.method().as_str().to_string();

    AdminRequest {
        method,
        path,
        query,
        headers,
        body,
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
    }
}
