use std::path::{Component, Path};
use std::sync::Arc;

use async_trait::async_trait;
use futures::FutureExt;
use laravel::auth::{Auth, Authenticatable};
use laravel::axum::extract::FromRequestParts;
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::hash::Password;
use laravel::http::header::HeaderName;
use laravel::http::{HeaderMap, HeaderValue, Request, Response, StatusCode};

use crate::auth::RequestAuth;
use crate::dsl::AuthUser;
use crate::error::AdminError;
use crate::server::TabletopAdmin;
use crate::server::context::GuardResolver;

// The media library's tables (see `TabletopServiceProvider::register`).
#[cfg(feature = "database")]
laravel::db::migrations!(fn migrations = "database/migrations");

/// Holds one or more [`TabletopAdmin`] panels registered in a Laravel for Rust application
/// (a container singleton).
#[derive(Clone)]
pub struct PanelRegistry {
    panels: Vec<TabletopAdmin>,
}

impl PanelRegistry {
    pub fn new(panels: Vec<TabletopAdmin>) -> Self {
        Self { panels }
    }

    /// The registered panels.
    pub fn panels(&self) -> &[TabletopAdmin] {
        &self.panels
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
/// The provider registers each panel's routes (one per endpoint of `docs/ai/wiring.md`) in
/// the `web` group, so every panel request runs `EncryptCookies`, `StartSession` and
/// `PreventRequestForgery` (CSRF: state changing requests need the `X-XSRF-TOKEN` the client
/// sends from the `XSRF-TOKEN` cookie). Panel pages render through the panel's own Inertia
/// middleware, added to its route group; don't add a second Inertia middleware to `web` for
/// the panel's prefix. Authentication stays the host's: register the session guard with
/// `with_auth` and hand its user type to [`TabletopServiceProvider::auth`].
pub struct TabletopServiceProvider {
    panels: Vec<TabletopAdmin>,
    guard: Option<GuardResolver>,
    excluded: Vec<crate::server::routes::Exclude>,
}

impl TabletopServiceProvider {
    /// Registers a single admin panel.
    pub fn new(admin: TabletopAdmin) -> Self {
        Self {
            panels: vec![admin],
            guard: None,
            excluded: Vec::new(),
        }
    }

    /// Registers multiple admin panels (e.g. `/admin` and `/billing`) on one app.
    pub fn panels(panels: impl IntoIterator<Item = TabletopAdmin>) -> Self {
        Self {
            panels: panels.into_iter().collect(),
            guard: None,
            excluded: Vec::new(),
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
    /// Keeps the host's middleware `M` off the panels' routes, wherever the host added it (the
    /// `web` group included). For the host's own Inertia middleware, which the skeleton runs in
    /// the `web` group: the panel runs its own, and a second one on the same request takes the
    /// flashed validation errors and shared props first, so forms show no errors.
    ///
    /// ```ignore
    /// TabletopServiceProvider::new(admin::panel())
    ///     .without_middleware::<crate::http::middleware::HandleInertiaRequests>()
    /// ```
    #[must_use]
    pub fn without_middleware<M: 'static>(mut self) -> Self {
        self.excluded.push(crate::server::routes::exclude::<M>);
        self
    }

    /// `map` turns the host's user into the panel's [`AuthUser`].
    #[must_use]
    pub fn auth<U: Authenticatable>(
        mut self,
        map: impl Fn(&U) -> AuthUser + Send + Sync + 'static,
    ) -> Self {
        let map: UserMap<U> = Arc::new(map);
        self.guard = Some(Arc::new(move |parts| {
            let map = Arc::clone(&map);
            async move {
                // `Auth::of` is crate-private since laravel-rust 0.3; the extractor reads the same
                // request-scoped cache, which a cloned `Parts` shares through its extensions.
                let auth = Auth::<U>::from_request_parts(&mut parts.clone(), &()).await?;
                Ok(Arc::new(FrameworkAuth { auth, map }) as Arc<dyn RequestAuth>)
            }
            .boxed()
        }));
        self
    }

    /// Each panel's web routes, and the MCP endpoints of the panels with an agent.
    fn register_routes(&self, app: &mut Registrar) {
        let panels: Vec<Arc<TabletopAdmin>> = self.panels.iter().cloned().map(Arc::new).collect();
        let guard = self.guard.clone();
        let excluded = self.excluded.clone();
        let agents: Vec<Arc<TabletopAdmin>> =
            panels.iter().filter(|p| p.mcp.is_some()).cloned().collect();
        app.routing().web(move |route| {
            for admin in &panels {
                crate::server::routes::register(route, admin, guard.clone(), &excluded);
            }
        });
        // MCP endpoints live in the `api` group: no session, no CSRF; the agent's token is
        // its auth.
        if !agents.is_empty() {
            app.routing().api(move |route| {
                for admin in &agents {
                    crate::server::mcp::register(route, admin);
                }
            });
        }
    }
}

impl ServiceProvider for TabletopServiceProvider {
    fn register(&self, app: &mut Registrar) {
        let registry = PanelRegistry::new(self.panels.clone());
        // The panel's own words (`Save`, `Sign in`) by language; the app's lang files win.
        app.translations(laravel::embed!("lang"));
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

        // `tbtop:media-regenerate`, for panels with a media library.
        if self.panels.iter().any(|p| p.media.is_some()) {
            app.commands().add::<crate::RegenerateMedia>();
        }

        // `tbtop:skills`: the crate's agent skills, copied into the app and listed in AGENTS.md.
        app.commands().add::<crate::InstallSkills>();

        // `make:tbtop-resource`: pages over a database table, written into the app.
        #[cfg(feature = "database")]
        app.commands().add::<crate::scaffold::MakeResource>();

        // The media library's tables, only for a panel on `SqlMediaLibrary` (skipped where
        // PHP made them).
        #[cfg(feature = "database")]
        if self
            .panels
            .iter()
            .any(|p| p.media.as_ref().is_some_and(|m| m.uses_package_tables()))
        {
            app.migrations().add(migrations());
        }

        // The embedded client's files at /vendor/tbtop-admin/, once for every panel on it.
        if self
            .panels
            .iter()
            .any(|p| p.config.client == crate::server::PanelClient::Embedded)
        {
            app.routing().assets(
                crate::server::panel::CLIENT_NAMESPACE,
                crate::server::panel::client_bundle(),
            );
        }

        self.register_routes(app);
    }
}

type UserMap<U> = Arc<dyn Fn(&U) -> AuthUser + Send + Sync>;

/// [`RequestAuth`] over Laravel for Rust's session guard.
struct FrameworkAuth<U: Authenticatable> {
    auth: Auth<U>,
    map: UserMap<U>,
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

    async fn check_password(&self, password: &str) -> Result<bool, AdminError> {
        Ok(self.auth.check_password(&Password::from(password)).await?)
    }

    async fn update_password(&self, password: &str) -> Result<(), AdminError> {
        Ok(self.auth.update_password(&Password::from(password)).await?)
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
