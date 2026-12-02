use std::collections::HashMap;
use std::marker::PhantomData;
use std::path::{Component, Path};
use std::str::FromStr;
use std::sync::Arc;

use async_trait::async_trait;
use laravel::auth::{Auth, Authenticatable};
use laravel::container::{Inject, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::hash::Password;
use laravel::http::header::HeaderName;
use laravel::http::{HeaderMap, HeaderValue, Request, Response, StatusCode, UploadedFile};
use laravel::routing::Router;
use serde_json::Value;

use crate::auth::RequestAuth;
use crate::dsl::AuthUser;
use crate::error::AdminError;
use crate::server::admin::{FLASH_SESSION_KEY, LOCALE_SESSION_KEY};
use crate::server::{
    AdminBody, AdminRequest, AdminResponse, Flash, TabletopAdmin, UploadedPart, UrlSigner,
};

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
            if matched && best.is_none_or(|(len, _)| prefix.len() >= len) {
                best = Some((prefix.len(), panel));
            }
        }
        best.map(|(_, p)| p)
    }
}

/// Turns the host's user model into the panel's [`AuthUser`] (the shared `tbtop.user` prop).
pub struct UserMapper<U>(Arc<dyn Fn(&U) -> AuthUser + Send + Sync>);

type RouteRegistrar = fn(&mut Router, &str);

/// The host's session guard, as [`TabletopServiceProvider::auth`] registered it.
#[derive(Clone)]
struct GuardBinding {
    register: Arc<dyn Fn(&mut Registrar) + Send + Sync>,
    routes: RouteRegistrar,
}

/// Explicit Laravel for Rust [`ServiceProvider`] for Tabletop Admin.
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
/// The provider registers the panels and their routes in the `web` group, so every panel
/// request runs `EncryptCookies`, `StartSession` and `PreventRequestForgery` (CSRF: state
/// changing requests need the `X-XSRF-TOKEN` the client sends from the `XSRF-TOKEN` cookie).
/// Authentication stays the host's: register the session guard with `with_auth` and hand
/// its user type to [`TabletopServiceProvider::auth`].
pub struct TabletopServiceProvider {
    panels: Vec<TabletopAdmin>,
    guard: Option<GuardBinding>,
}

impl TabletopServiceProvider {
    /// Registers a single admin panel.
    pub fn new(admin: TabletopAdmin) -> Self {
        Self {
            panels: vec![admin],
            guard: None,
        }
    }

    /// Registers multiple admin panels (e.g. `/admin` and `/billing`) on one app.
    pub fn panels(panels: impl IntoIterator<Item = TabletopAdmin>) -> Self {
        Self {
            panels: panels.into_iter().collect(),
            guard: None,
        }
    }

    /// Appends another admin panel to this provider.
    #[must_use]
    pub fn with_panel(mut self, admin: TabletopAdmin) -> Self {
        self.panels.push(admin);
        self
    }

    /// Reads the signed-in user from the application's session guard for `U`
    /// (`laravel::auth::Auth<U>`, registered with `with_auth(|auth, _| auth.session::<P>())`),
    /// and signs users in and out through it (`LoginPage`, `POST {prefix}/logout`).
    /// `map` turns the host's user into the panel's [`AuthUser`].
    #[must_use]
    pub fn auth<U: Authenticatable>(
        mut self,
        map: impl Fn(&U) -> AuthUser + Send + Sync + 'static,
    ) -> Self {
        let map: Arc<dyn Fn(&U) -> AuthUser + Send + Sync> = Arc::new(map);
        self.guard = Some(GuardBinding {
            register: Arc::new(move |app: &mut Registrar| {
                let map = Arc::clone(&map);
                app.singleton(move |_container| {
                    let map = Arc::clone(&map);
                    async move { Ok(UserMapper::<U>(map)) }
                });
            }),
            routes: register_routes::<Guarded<U>>,
        });
        self
    }
}

impl ServiceProvider for TabletopServiceProvider {
    fn register(&self, app: &mut Registrar) {
        let registry = PanelRegistry::new(self.panels.clone());
        let prefixes: Vec<String> = self
            .panels
            .iter()
            .map(|p| p.prefix().trim_end_matches('/').to_string())
            .collect();

        if let Some(admin) = self.panels.first().cloned() {
            app.singleton(move |_container| {
                let admin = admin.clone();
                async move { Ok(admin) }
            });
        }

        app.singleton(move |_container| {
            let registry = registry.clone();
            async move { Ok(registry) }
        });

        let routes = match &self.guard {
            Some(guard) => {
                (guard.register)(app);
                guard.routes
            }
            None => register_routes::<Guest>,
        };

        app.routing().web(move |route| {
            for prefix in &prefixes {
                routes(route, prefix);
            }
        });
    }
}

/// Which handler serves the panel routes: with or without the host's guard.
trait Dispatcher: 'static {
    fn register(route: &mut Router, uri: &str);
}

struct Guest;
struct Guarded<U>(PhantomData<fn() -> U>);

impl Dispatcher for Guest {
    fn register(route: &mut Router, uri: &str) {
        route.any(uri, dispatch_guest);
    }
}

impl<U: Authenticatable> Dispatcher for Guarded<U> {
    fn register(route: &mut Router, uri: &str) {
        route.any(uri, dispatch_guarded::<U>);
    }
}

fn register_routes<D: Dispatcher>(route: &mut Router, prefix: &str) {
    let (root, wildcard) = if prefix.is_empty() {
        ("/".to_string(), "/{*rest}".to_string())
    } else {
        (prefix.to_string(), format!("{prefix}/{{*rest}}"))
    };
    D::register(route, &root);
    D::register(route, &wildcard);
}

async fn dispatch_guest(registry: Inject<PanelRegistry>, request: Request) -> Response {
    dispatch(&registry, request, None).await
}

async fn dispatch_guarded<U: Authenticatable>(
    registry: Inject<PanelRegistry>,
    mapper: Inject<UserMapper<U>>,
    auth: Auth<U>,
    request: Request,
) -> Response {
    let guard = FrameworkAuth {
        auth,
        map: Arc::clone(&mapper.0),
    };
    dispatch(&registry, request, Some(Arc::new(guard))).await
}

/// [`RequestAuth`] over Laravel for Rust's session guard.
struct FrameworkAuth<U: Authenticatable> {
    auth: Auth<U>,
    map: Arc<dyn Fn(&U) -> AuthUser + Send + Sync>,
}

#[async_trait]
impl<U: Authenticatable> RequestAuth for FrameworkAuth<U> {
    async fn user(&self) -> Result<Option<AuthUser>, AdminError> {
        Ok(self.auth.user().await?.map(|u| (self.map)(&u)))
    }

    async fn attempt(
        &self,
        login: &str,
        password: &str,
        remember: bool,
    ) -> Result<Option<AuthUser>, AdminError> {
        let password = Password::from(password);
        let Some(user) = self.auth.validate(login, &password).await? else {
            return Ok(None);
        };
        self.auth.login(&user).remember(remember).await?;
        Ok(Some((self.map)(&user)))
    }

    async fn logout(&self) -> Result<(), AdminError> {
        Ok(self.auth.logout().await?)
    }
}

/// The multipart fields panel uploads send (`uploads/{field}`, `api/media/upload`, `replace`).
#[laravel::input]
struct MultipartUpload {
    file: Option<UploadedFile>,
    #[serde(rename = "folderId")]
    folder_id: Option<String>,
}

async fn dispatch(
    registry: &PanelRegistry,
    request: Request,
    auth: Option<Arc<dyn RequestAuth>>,
) -> Response {
    let Some(admin) = registry.match_panel(request.path()) else {
        return into_laravel_response(AdminResponse::json(
            404,
            serde_json::json!({ "message": "Admin panel not found." }),
        ));
    };
    let mut admin_req = match from_laravel_request(&request).await {
        Ok(req) => req,
        Err(err) => return into_laravel_response(AdminResponse::from_error(err)),
    };
    admin_req.auth = auth;

    let res = admin.handle(admin_req).await;
    persist_session(&request, &res);
    into_laravel_response(res)
}

/// Stores the response's flash and locale in the framework session.
fn persist_session(request: &Request, res: &AdminResponse) {
    if res.flash.is_none() && res.locale.is_none() {
        return;
    }
    let session = match request.session() {
        Ok(session) => session,
        Err(err) => {
            tracing::error!(error = %err, "tbtop-admin: no session to flash into (panel routes must be in the `web` group)");
            return;
        }
    };
    if let Some(flash) = &res.flash {
        session.flash(FLASH_SESSION_KEY, flash);
    }
    if let Some(locale) = &res.locale {
        session.put(LOCALE_SESSION_KEY, locale);
    }
}

const FORWARDED_HEADERS: [&str; 9] = [
    "x-inertia",
    "x-inertia-version",
    "x-inertia-partial-data",
    "x-inertia-partial-component",
    "x-requested-with",
    "accept",
    "accept-language",
    "content-type",
    "referer",
];

async fn from_laravel_request(request: &Request) -> Result<AdminRequest, AdminError> {
    let mut req = AdminRequest::new(request.method().as_str(), request.path());
    req.raw_query = request.uri().query().map(String::from);
    if let Some(qs) = request.uri().query() {
        req.query = url::form_urlencoded::parse(qs.as_bytes())
            .into_owned()
            .collect::<HashMap<_, _>>();
    }
    for name in FORWARDED_HEADERS {
        if let Some(val) = request.header(name) {
            req.headers.insert(name.to_string(), val.to_string());
        }
    }

    let is_multipart = request
        .header("content-type")
        .is_some_and(|ct| ct.to_ascii_lowercase().starts_with("multipart/form-data"));
    if is_multipart {
        let form: MultipartUpload = request.parse()?;
        if let Some(file) = form.file {
            req.file = Some(UploadedPart {
                filename: file.client_name().to_string(),
                content_type: file
                    .content_type()
                    .unwrap_or("application/octet-stream")
                    .to_string(),
                bytes: file.bytes().await.map_err(AdminError::internal)?,
            });
        }
        req.body = Some(serde_json::json!({ "folderId": form.folder_id }));
    } else if let Some(bytes) = request.content().filter(|b| !b.is_empty()) {
        let body: Value =
            serde_json::from_slice(bytes).map_err(|e| AdminError::invalid_payload(&e))?;
        req.body = Some(body);
    }

    match request.session() {
        Ok(session) => {
            req.flash = session.get::<Flash>(FLASH_SESSION_KEY).unwrap_or_default();
            req.locale = session.get::<String>(LOCALE_SESSION_KEY);
        }
        Err(err) => tracing::warn!(error = %err, "tbtop-admin: panel request without a session"),
    }
    match request.encrypter() {
        Ok(encrypter) => req.signer = UrlSigner::new(encrypter.keys().map(<[u8]>::to_vec)),
        Err(err) => {
            tracing::warn!(error = %err, "tbtop-admin: no APP_KEY, private upload URLs are disabled")
        }
    }
    Ok(req)
}

fn into_laravel_response(res: AdminResponse) -> Response {
    let status = StatusCode::from_u16(res.status).unwrap_or_else(|_| {
        tracing::error!(
            status = res.status,
            "tbtop-admin produced an invalid status code"
        );
        StatusCode::INTERNAL_SERVER_ERROR
    });
    let mut header_map = HeaderMap::new();
    for (k, v) in res.headers {
        match (HeaderName::from_str(&k), HeaderValue::from_str(&v)) {
            (Ok(name), Ok(val)) => {
                header_map.insert(name, val);
            }
            _ => tracing::warn!(header = %k, "tbtop-admin dropped an invalid response header"),
        }
    }
    match res.body {
        AdminBody::Json(val) => match serde_json::to_vec(&val) {
            Ok(body) => Response::new((status, header_map, body)),
            Err(err) => into_laravel_response(AdminResponse::from_error(AdminError::internal(err))),
        },
        AdminBody::Text(text) => Response::new((status, header_map, text)),
        AdminBody::Bytes(bytes) => Response::new((status, header_map, bytes)),
        AdminBody::Empty => Response::new((status, header_map, Vec::<u8>::new())),
    }
}

/// Serves built Vite assets under `url_prefix` (e.g. `"/build/"`) from `build_dir`
/// with path-traversal protection and immutable cache headers.
pub async fn serve_vite_asset(
    build_dir: impl AsRef<Path>,
    url_prefix: &str,
    request: &Request,
) -> Response {
    let not_found = || Response::new((StatusCode::NOT_FOUND, "Not found"));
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
        return not_found();
    }

    let full = build_dir.as_ref().join(rel_path);
    let bytes = match tokio::fs::read(&full).await {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return not_found(),
        Err(err) => {
            tracing::error!(error = %err, path = %full.display(), "failed to read Vite asset");
            return not_found();
        }
    };
    let mime = mime_guess::from_path(&full).first_or_octet_stream();
    let content_type = match mime.type_() {
        mime_guess::mime::TEXT | mime_guess::mime::APPLICATION
            if mime.get_param(mime_guess::mime::CHARSET).is_none()
                && matches!(mime.subtype().as_str(), "javascript" | "css" | "json") =>
        {
            format!("{}; charset=utf-8", mime.essence_str())
        }
        _ => mime.essence_str().to_string(),
    };
    let mut headers = HeaderMap::new();
    if let Ok(ct) = HeaderValue::from_str(&content_type) {
        headers.insert(HeaderName::from_static("content-type"), ct);
    }
    headers.insert(
        HeaderName::from_static("cache-control"),
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );
    Response::new((StatusCode::OK, headers, bytes))
}
