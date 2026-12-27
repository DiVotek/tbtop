//! [`TabletopAdmin`]: one panel's pages, backends and host hooks.

use std::sync::Arc;

use crate::dsl::{AuthUser, ContentLocales, RenderContext};
use crate::error::AdminError;
use crate::validation::{HostRule, HostRules, Validator};

use super::driver::{InMemoryDriver, QueryDriver};
use super::mcp::McpConfig;
use super::media::{DefaultSvgSanitizer, InMemoryMediaLibrary, MediaLibrary, SvgSanitizer};
use super::page_url::{PageUrlError, PageUrls};
use super::panel::{
    AbilityConfigurer, Disk, InMemoryDisk, InMemoryNotificationStore, NotificationStore, Page,
    PanelConfig,
};

/// Session key the panel stores the chosen UI locale under (`POST {prefix}/locale`).
pub const LOCALE_SESSION_KEY: &str = "tbtop.locale";
/// Where laravel (and laravel-rust's `Redirect::intended`) keep the page a guest was sent
/// away from; [`LoginPage`](crate::LoginPage) returns there after sign-in.
pub const INTENDED_SESSION_KEY: &str = "url.intended";

type LogoutHandler = Arc<dyn Fn(Option<&AuthUser>) + Send + Sync>;

/// Routes added with [`TabletopAdmin::routes`].
pub(crate) type PanelRoutes = Arc<dyn Fn(&mut laravel::routing::Router) + Send + Sync>;

/// Core Tabletop admin panel runtime, shared as a singleton in the Laravel for Rust container.
///
/// [`TabletopServiceProvider`](crate::TabletopServiceProvider) registers one route per
/// endpoint of `docs/ai/wiring.md` for each panel.
///
/// Backends are explicit: [`TabletopAdmin::new`] starts with none, and an endpoint whose
/// backend is missing answers `404` (media, notifications, uploads) or `500` (tables) and
/// logs why. [`TabletopAdmin::in_memory`] wires in-memory backends for tests and prototypes.
#[derive(Clone)]
pub struct TabletopAdmin {
    pub config: PanelConfig,
    pub(crate) pages: Vec<Arc<dyn Page>>,
    pub(crate) driver: Option<Arc<dyn QueryDriver>>,
    pub(crate) notifications: Option<Arc<dyn NotificationStore>>,
    pub(crate) disk: Option<Arc<dyn Disk>>,
    pub(crate) media: Option<Arc<dyn MediaLibrary>>,
    pub(crate) svg_sanitizer: Arc<dyn SvgSanitizer>,
    ability_configurer: Option<AbilityConfigurer>,
    logout_handler: Option<LogoutHandler>,
    host_rules: HostRules,
    pub(crate) routes: Vec<PanelRoutes>,
    pub(crate) gate: Option<Arc<dyn PanelGate>>,
    pub(crate) mcp: Option<Arc<McpConfig>>,
}

impl TabletopAdmin {
    /// A panel with no data backends; add them with [`driver`](Self::driver),
    /// [`notifications`](Self::notifications), [`disk`](Self::disk), [`media`](Self::media).
    pub fn new(config: PanelConfig) -> Self {
        Self {
            config,
            pages: Vec::new(),
            driver: None,
            notifications: None,
            disk: None,
            media: None,
            svg_sanitizer: Arc::new(DefaultSvgSanitizer),
            ability_configurer: None,
            logout_handler: None,
            host_rules: HostRules::default(),
            routes: Vec::new(),
            gate: None,
            mcp: None,
        }
    }

    /// A panel on in-memory backends (data lost on restart). For tests and prototypes only.
    pub fn in_memory(config: PanelConfig) -> Self {
        Self::new(config)
            .driver(Arc::new(InMemoryDriver::new()))
            .notifications(Arc::new(InMemoryNotificationStore::new()))
            .disk(Arc::new(InMemoryDisk::new()))
            .media(Arc::new(InMemoryMediaLibrary::new()))
    }

    /// Registers a validation [`HostRule`] answering to the Laravel rule `name`; a rule
    /// with neither a built-in check nor a registration fails validation with a `500`.
    #[must_use]
    pub fn host_rule(mut self, name: impl Into<String>, rule: impl HostRule + 'static) -> Self {
        self.host_rules.insert(name, rule);
        self
    }

    /// Registers a host callback invoked on `POST {prefix}/logout`, after the guard signed
    /// out; it receives the user who signed out.
    #[must_use]
    pub fn on_logout(mut self, f: impl Fn(Option<&AuthUser>) + Send + Sync + 'static) -> Self {
        self.logout_handler = Some(Arc::new(f));
        self
    }

    /// Adds routes under the panel's prefix and middleware, for a package's or the host's own
    /// endpoints (a field's search, say): paths are relative to the prefix. They run behind
    /// the panel's sign-in check: when the panel requires auth, a guest gets a `401` (JSON)
    /// or the login redirect, as on a page.
    ///
    /// ```ignore
    /// admin.routes(|route| {
    ///     route.post("/entry-search", entry_search);
    /// })
    /// ```
    #[must_use]
    pub fn routes(
        mut self,
        routes: impl Fn(&mut laravel::routing::Router) + Send + Sync + 'static,
    ) -> Self {
        self.routes.push(Arc::new(routes));
        self
    }

    /// Who of the signed-in users may use the panel: one the gate refuses gets a `403` on
    /// every page and endpoint but the public ones (a guest is still sent to sign in). For a
    /// package whose panel serves only some of the host's users (PHP's `EnsureCmsAdmin`).
    #[must_use]
    pub fn gate(mut self, gate: impl PanelGate + 'static) -> Self {
        self.gate = Some(Arc::new(gate));
        self
    }

    /// Serves the panel to AI agents over MCP at `POST /api/{prefix}/{path}`: `search`,
    /// `query` and `execute` over its pages, as the user `config` authenticates. See
    /// [`McpConfig`].
    #[must_use]
    pub fn mcp(mut self, config: McpConfig) -> Self {
        self.mcp = Some(Arc::new(config));
        self
    }

    #[must_use]
    pub fn page(mut self, page: impl Page + 'static) -> Self {
        self.pages.push(Arc::new(page));
        self
    }

    #[must_use]
    pub fn pages(mut self, pages: Vec<Arc<dyn Page>>) -> Self {
        self.pages.extend(pages);
        self
    }

    #[must_use]
    pub fn driver(mut self, driver: Arc<dyn QueryDriver>) -> Self {
        self.driver = Some(driver);
        self
    }

    #[must_use]
    pub fn notifications(mut self, store: Arc<dyn NotificationStore>) -> Self {
        self.notifications = Some(store);
        self
    }

    #[must_use]
    pub fn disk(mut self, disk: Arc<dyn Disk>) -> Self {
        self.disk = Some(disk);
        self
    }

    /// Replaces the built-in [`DefaultSvgSanitizer`], which cleans every SVG the media
    /// library and upload fields store (PHP `Media\SvgSanitizer`).
    #[must_use]
    pub fn svg_sanitizer(mut self, sanitizer: impl SvgSanitizer + 'static) -> Self {
        self.svg_sanitizer = Arc::new(sanitizer);
        self
    }

    #[must_use]
    pub fn media(mut self, media: Arc<dyn MediaLibrary>) -> Self {
        self.media = Some(media);
        self
    }

    #[must_use]
    pub fn configure_abilities(
        mut self,
        f: impl Fn(&RenderContext) + Send + Sync + 'static,
    ) -> Self {
        self.ability_configurer = Some(Arc::new(f));
        self
    }

    pub fn prefix(&self) -> &str {
        &self.config.prefix
    }

    /// The panel's registered pages, in registration order.
    pub fn registered_pages(&self) -> &[Arc<dyn Page>] {
        &self.pages
    }

    pub(crate) fn validator(&self) -> Validator<'_> {
        let validator = Validator::new().host_rules(self.host_rules.clone());
        match self.driver.as_deref() {
            Some(driver) => validator.driver(driver),
            None => validator,
        }
    }

    /// The content locales translatable fields validate under, with the panel's default
    /// locale as the default when it is one of them.
    pub(crate) fn content_locales(&self) -> ContentLocales {
        ContentLocales::new(
            self.config.content_locales.iter().cloned(),
            &self.config.default_locale,
        )
    }

    pub(crate) fn query_driver(&self) -> Result<&dyn QueryDriver, AdminError> {
        self.driver.as_deref().ok_or_else(|| {
            AdminError::internal_message("no QueryDriver configured: call TabletopAdmin::driver()")
        })
    }

    /// The render context of one request: user, UI locale (a supported `locale` wins over
    /// the session's), content locales and the host's abilities.
    pub(crate) fn render_context(
        &self,
        user: Option<AuthUser>,
        locale: Option<&str>,
    ) -> RenderContext {
        let locale = locale
            .filter(|l| self.config.locales.iter().any(|known| known == l))
            .map_or_else(|| self.config.default_locale.clone(), String::from);
        let mut ctx = RenderContext::default();
        ctx.user = user;
        ctx.locale = locale;
        ctx.content_locales = self.config.content_locales.clone();
        ctx.unsaved_guard = self.config.unsaved_guard;
        ctx.page_urls = self.page_urls();
        if let Some(ref cfg) = self.ability_configurer {
            cfg(&ctx);
        }
        ctx
    }

    /// The URL of page `P` in this panel; see [`Page::url`] for the rules.
    pub fn url_for<P: Page>(
        &self,
        params: &[(&str, &dyn std::fmt::Display)],
    ) -> Result<String, PageUrlError> {
        self.page_urls().to::<P>(params)
    }

    fn page_urls(&self) -> Arc<PageUrls> {
        Arc::new(PageUrls::new(&self.config.prefix, &self.pages))
    }

    pub(crate) fn logged_out(&self, user: Option<&AuthUser>) {
        if let Some(ref handler) = self.logout_handler {
            handler(user);
        }
    }

    /// `{prefix}/{path}` without a trailing slash (`{prefix}` for the root page).
    pub(crate) fn url(&self, path: &str) -> String {
        let prefix = self.config.prefix.trim_end_matches('/');
        let path = path.trim_matches('/');
        match (prefix.is_empty(), path.is_empty()) {
            (true, true) => "/".into(),
            (_, true) => prefix.into(),
            _ => format!("{prefix}/{path}"),
        }
    }
}

/// Decides whether a signed-in user may use a panel ([`TabletopAdmin::gate`]).
#[async_trait::async_trait]
pub trait PanelGate: Send + Sync {
    async fn allows(&self, user: &AuthUser) -> Result<bool, crate::error::AdminError>;
}
