use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::auth::RequestAuth;
use crate::dsl::form::rule_entries_of;
use crate::dsl::{
    ActionCtx, AuthUser, Effects, FormSubmitCtx, IntoNode, RenderContext, S, SortDir,
};
use crate::error::AdminError;
use crate::validation::{HostRule, HostRules, Validator};

use super::driver::{Aggregate, Clause, InMemoryDriver, QueryDriver, TableQuery};
use super::export;
use super::media::{InMemoryMediaLibrary, MediaLibrary, MediaListQuery};
use super::panel::{
    AbilityConfigurer, Disk, InMemoryDisk, InMemoryNotificationStore, NavItem, NotificationStore,
    Page, PanelConfig, StoredFile,
};
use super::signing::UrlSigner;

/// Session key the provider stores flashed effects + errors under.
pub const FLASH_SESSION_KEY: &str = "tbtop.flash";
/// Session key the provider stores the chosen UI locale under.
pub const LOCALE_SESSION_KEY: &str = "tbtop.locale";

/// Effects and validation errors flashed to the next page load (Inertia's `flash` / `errors`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Flash {
    #[serde(default)]
    pub effects: Vec<Value>,
    #[serde(default)]
    pub errors: Map<String, Value>,
}

impl Flash {
    pub fn is_empty(&self) -> bool {
        self.effects.is_empty() && self.errors.is_empty()
    }
}

/// A file from a multipart request (`file` field).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadedPart {
    pub filename: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// Framework-agnostic HTTP request envelope handled by [`TabletopAdmin`].
///
/// [`TabletopServiceProvider`](crate::TabletopServiceProvider) builds it from a Laravel for
/// Rust request: the user comes from the host's guard (`auth`), `flash` and `locale` from the
/// session, `signer` from the application key. Nothing here is read from a client header
/// that could impersonate a user.
#[derive(Clone)]
pub struct AdminRequest {
    pub method: String,
    pub path: String,
    pub query: HashMap<String, String>,
    /// The query string as sent, for repeated keys (`columns[]=a&columns[]=b`).
    pub raw_query: Option<String>,
    pub headers: HashMap<String, String>,
    pub body: Option<Value>,
    /// The multipart `file` field, already read by the framework.
    pub file: Option<UploadedPart>,
    /// A user the host authenticated out of band (tests, non-session hosts). Takes precedence
    /// over `auth`.
    pub user: Option<AuthUser>,
    /// The host's guard for this request.
    pub auth: Option<Arc<dyn RequestAuth>>,
    /// Effects/errors flashed by the previous request.
    pub flash: Flash,
    /// UI locale stored in the session by `POST {prefix}/locale`.
    pub locale: Option<String>,
    /// Signs private-upload preview URLs; `None` when the app has no key.
    pub signer: Option<UrlSigner>,
}

impl std::fmt::Debug for AdminRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdminRequest")
            .field("method", &self.method)
            .field("path", &self.path)
            .field("query", &self.query)
            .field("user", &self.user)
            .field("has_auth", &self.auth.is_some())
            .finish_non_exhaustive()
    }
}

impl AdminRequest {
    pub fn new(method: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            method: method.into().to_ascii_uppercase(),
            path: path.into(),
            query: HashMap::new(),
            raw_query: None,
            headers: HashMap::new(),
            body: None,
            file: None,
            user: None,
            auth: None,
            flash: Flash::default(),
            locale: None,
            signer: None,
        }
    }

    pub fn get(path: impl Into<String>) -> Self {
        Self::new("GET", path)
    }

    pub fn post(path: impl Into<String>, body: Value) -> Self {
        Self::new("POST", path).with_body(body)
    }

    /// A multipart `POST` carrying one `file` field plus text `fields`.
    pub fn post_file(path: impl Into<String>, file: UploadedPart, fields: Value) -> Self {
        let mut req = Self::new("POST", path).with_body(fields);
        req.file = Some(file);
        req
    }

    pub fn patch(path: impl Into<String>, body: Value) -> Self {
        Self::new("PATCH", path).with_body(body)
    }

    pub fn delete(path: impl Into<String>) -> Self {
        Self::new("DELETE", path)
    }

    #[must_use]
    pub fn with_body(mut self, body: Value) -> Self {
        self.body = Some(body);
        self
    }

    #[must_use]
    pub fn with_header(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.headers.insert(k.into().to_lowercase(), v.into());
        self
    }

    #[must_use]
    pub fn with_query(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.query.insert(k.into(), v.into());
        self
    }

    #[must_use]
    pub fn with_user(mut self, user: AuthUser) -> Self {
        self.user = Some(user);
        self
    }

    #[must_use]
    pub fn with_auth(mut self, auth: Arc<dyn RequestAuth>) -> Self {
        self.auth = Some(auth);
        self
    }

    #[must_use]
    pub fn with_flash(mut self, flash: Flash) -> Self {
        self.flash = flash;
        self
    }

    #[must_use]
    pub fn with_signer(mut self, signer: UrlSigner) -> Self {
        self.signer = Some(signer);
        self
    }

    pub fn is_inertia(&self) -> bool {
        self.headers
            .get("x-inertia")
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
    }

    /// A JSON client (`fetch` from the table/select/upload code), not a page visit.
    pub fn wants_json(&self) -> bool {
        !self.is_inertia()
            && (self
                .headers
                .get("accept")
                .is_some_and(|a| a.contains("/json") || a.contains("+json"))
                || self
                    .headers
                    .get("x-requested-with")
                    .is_some_and(|v| v.eq_ignore_ascii_case("XMLHttpRequest")))
    }

    /// Every value of a repeated query key, in order (falls back to `query`).
    pub fn query_values(&self, name: &str) -> Vec<String> {
        match &self.raw_query {
            Some(raw) => url::form_urlencoded::parse(raw.as_bytes())
                .filter(|(k, _)| k == name)
                .map(|(_, v)| v.into_owned())
                .collect(),
            None => self.query.get(name).cloned().into_iter().collect(),
        }
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

/// Framework-agnostic HTTP response emitted by [`TabletopAdmin`].
#[derive(Debug, Clone)]
pub struct AdminResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: AdminBody,
    /// Effects/errors to flash to the next request (stored in the session by the provider).
    pub flash: Option<Flash>,
    /// UI locale to remember in the session.
    pub locale: Option<String>,
}

#[derive(Debug, Clone)]
pub enum AdminBody {
    Json(Value),
    Text(String),
    Bytes(Vec<u8>),
    Empty,
}

impl AdminResponse {
    fn with_body(status: u16, content_type: Option<&str>, body: AdminBody) -> Self {
        let mut headers = HashMap::new();
        if let Some(ct) = content_type {
            headers.insert("content-type".into(), ct.to_string());
        }
        Self {
            status,
            headers,
            body,
            flash: None,
            locale: None,
        }
    }

    pub fn json(status: u16, value: Value) -> Self {
        Self::with_body(status, Some("application/json"), AdminBody::Json(value))
    }

    /// Serializes `value` as a JSON response; a serialization failure is our bug (`500`).
    pub fn json_of(status: u16, value: &impl Serialize) -> Self {
        match serde_json::to_value(value) {
            Ok(v) => Self::json(status, v),
            Err(err) => Self::from_error(AdminError::internal(err)),
        }
    }

    pub fn no_content() -> Self {
        Self::with_body(204, None, AdminBody::Empty)
    }

    pub fn inertia(page_object: Value) -> Self {
        Self::json(200, page_object)
            .with_header("x-inertia", "true")
            .with_header("vary", "X-Inertia")
    }

    pub fn html(html: String) -> Self {
        Self::with_body(200, Some("text/html; charset=utf-8"), AdminBody::Text(html))
    }

    pub fn redirect(location: impl Into<String>) -> Self {
        Self::with_body(302, None, AdminBody::Empty).with_header("location", location)
    }

    pub fn see_other(location: impl Into<String>) -> Self {
        Self::with_body(303, None, AdminBody::Empty).with_header("location", location)
    }

    pub fn bytes(content_type: impl Into<String>, filename: Option<&str>, bytes: Vec<u8>) -> Self {
        let ct = content_type.into();
        let res = Self::with_body(200, Some(&ct), AdminBody::Bytes(bytes));
        match filename {
            Some(name) => res.with_header("content-disposition", export::attachment(name)),
            None => res,
        }
    }

    pub fn from_error(err: AdminError) -> Self {
        Self::json(err.status_code(), err.to_body())
    }

    #[must_use]
    pub fn with_header(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.headers.insert(k.into().to_lowercase(), v.into());
        self
    }

    #[must_use]
    pub fn with_status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }

    #[must_use]
    pub fn with_flash(mut self, flash: Flash) -> Self {
        self.flash = (!flash.is_empty()).then_some(flash);
        self
    }

    pub fn as_json(&self) -> Option<&Value> {
        match &self.body {
            AdminBody::Json(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match &self.body {
            AdminBody::Text(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match &self.body {
            AdminBody::Bytes(b) => Some(b),
            _ => None,
        }
    }
}

impl From<AdminError> for AdminResponse {
    fn from(err: AdminError) -> Self {
        Self::from_error(err)
    }
}

/// Core Tabletop admin panel runtime, shared as a singleton in the Laravel for Rust container.
///
/// Backends are explicit: [`TabletopAdmin::new`] starts with none, and an endpoint whose
/// backend is missing answers `404` (media, notifications, uploads) or `500` (tables) and
/// logs why. [`TabletopAdmin::in_memory`] wires in-memory backends for tests and prototypes.
#[derive(Clone)]
pub struct TabletopAdmin {
    pub config: PanelConfig,
    pages: Vec<Arc<dyn Page>>,
    driver: Option<Arc<dyn QueryDriver>>,
    notifications: Option<Arc<dyn NotificationStore>>,
    disk: Option<Arc<dyn Disk>>,
    media: Option<Arc<dyn MediaLibrary>>,
    ability_configurer: Option<AbilityConfigurer>,
    logout_handler: Option<LogoutHandler>,
    host_rules: HostRules,
}

type LogoutHandler = Arc<dyn Fn(&AdminRequest) + Send + Sync>;
type RouteParams = HashMap<String, String>;
/// A matched page: the page, its route params, the matched slug, and the endpoint segments.
type PageMatch = (Arc<dyn Page>, RouteParams, String, Vec<String>);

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
            ability_configurer: None,
            logout_handler: None,
            host_rules: HostRules::default(),
        }
    }

    /// Registers a validation [`HostRule`] answering to the Laravel rule `name`; a rule
    /// with neither a built-in check nor a registration fails validation with a `500`.
    #[must_use]
    pub fn host_rule(mut self, name: impl Into<String>, rule: impl HostRule + 'static) -> Self {
        self.host_rules.insert(name, rule);
        self
    }

    fn validator(&self) -> Validator<'_> {
        let validator = Validator::new().host_rules(self.host_rules.clone());
        match self.driver.as_deref() {
            Some(driver) => validator.driver(driver),
            None => validator,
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

    /// Registers a host callback invoked on `POST {prefix}/logout`, after the guard signed out.
    #[must_use]
    pub fn on_logout(mut self, f: impl Fn(&AdminRequest) + Send + Sync + 'static) -> Self {
        self.logout_handler = Some(Arc::new(f));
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

    fn query_driver(&self) -> Result<&dyn QueryDriver, AdminError> {
        self.driver.as_deref().ok_or_else(|| {
            AdminError::internal_message("no QueryDriver configured: call TabletopAdmin::driver()")
        })
    }

    /// Dispatches an incoming HTTP request to the matching panel or page-scoped endpoint.
    pub async fn handle(&self, req: AdminRequest) -> AdminResponse {
        let auth = req.auth.clone();
        crate::auth::with_auth(auth, self.dispatch(req)).await
    }

    async fn current_user(&self, req: &AdminRequest) -> Result<Option<AuthUser>, AdminError> {
        if let Some(user) = &req.user {
            return Ok(Some(user.clone()));
        }
        match &req.auth {
            Some(auth) => auth.user().await,
            None => Ok(None),
        }
    }

    /// The guest response when the panel requires auth: `401` for JSON clients, else a
    /// redirect to the login page.
    fn deny_guest(&self, req: &AdminRequest, user: Option<&AuthUser>) -> Option<AdminResponse> {
        if !self.config.require_auth || user.is_some() {
            return None;
        }
        let unauthenticated = || AdminResponse::json(401, json!({ "message": "Unauthenticated." }));
        if req.wants_json() {
            return Some(unauthenticated());
        }
        Some(match self.config.login_url {
            Some(ref login) => AdminResponse::redirect(login.clone()),
            None => unauthenticated(),
        })
    }

    fn home_href(&self, ctx: &RenderContext) -> Option<String> {
        self.navigation(ctx)
            .into_iter()
            .next()
            .map(|item| item.href)
    }

    async fn dispatch(&self, req: AdminRequest) -> AdminResponse {
        let user = match self.current_user(&req).await {
            Ok(user) => user,
            Err(err) => return AdminResponse::from_error(err),
        };

        let prefix = self.config.prefix.trim_end_matches('/');
        let rel = req
            .path
            .strip_prefix(prefix)
            .unwrap_or(&req.path)
            .trim_matches('/')
            .to_string();

        // Panel-owned endpoints (`/api/notifications`, `/api/media`, `/locale`, `/logout`)
        if rel == "api/notifications" || rel.starts_with("api/notifications/") {
            if let Some(res) = self.deny_guest(&req, user.as_ref()) {
                return res;
            }
            let sub = rel
                .trim_start_matches("api/notifications")
                .trim_matches('/');
            return self.handle_notifications(sub, &req, user.as_ref()).await;
        }
        if rel == "api/media" || rel.starts_with("api/media/") {
            if let Some(res) = self.deny_guest(&req, user.as_ref()) {
                return res;
            }
            let ctx = self.build_context(user, &req);
            if let Some(ref gate) = self.config.media_gate
                && !ctx.allows(gate, &[])
            {
                return AdminResponse::json(
                    403,
                    json!({ "message": "This action is unauthorized." }),
                );
            }
            let sub = rel.trim_start_matches("api/media").trim_matches('/');
            return self.handle_media_endpoint(sub, &req).await;
        }
        if req.method == "POST" && (rel == "locale" || rel == "logout") {
            return self.handle_panel_endpoint(&rel, &req).await;
        }

        let Some((page, params, matched_slug, sub_segments)) = self.match_page(&rel) else {
            if let Some(res) = self.deny_guest(&req, user.as_ref()) {
                return res;
            }
            let ctx = self.build_context(user, &req);
            // `GET {prefix}/` → the panel's home page (the logo link target).
            if rel.is_empty()
                && req.method == "GET"
                && let Some(home) = self.home_href(&ctx)
            {
                return AdminResponse::redirect(home);
            }
            return self.render_not_found(&ctx, &req);
        };

        // Auth guard check (host owns login; public auth pages bypass require_auth)
        if !page.is_public()
            && let Some(res) = self.deny_guest(&req, user.as_ref())
        {
            return res;
        }

        let mut ctx = self.build_context(user, &req);
        ctx.params = params;

        if !page.can_view(&ctx) {
            return AdminResponse::json(403, json!({ "message": "Forbidden." }));
        }

        let s = S::with_context(ctx.clone());
        let structure = match page.structure(&s).await {
            Ok(node) => node,
            Err(err) => return AdminResponse::from_error(err),
        };

        if sub_segments.is_empty() && (req.method == "GET" || req.method == "HEAD") {
            return self.render_page(
                page.as_ref(),
                &matched_slug,
                &s,
                structure.to_value(),
                &ctx,
                &req,
            );
        }

        self.handle_page_endpoint(&s, &matched_slug, &sub_segments, &req, &ctx)
            .await
    }

    fn build_context(&self, user: Option<AuthUser>, req: &AdminRequest) -> RenderContext {
        let locale = req
            .query
            .get("locale")
            .or(req.locale.as_ref())
            .filter(|l| self.config.locales.contains(l))
            .cloned()
            .unwrap_or_else(|| self.config.default_locale.clone());
        let mut ctx = RenderContext::default();
        ctx.user = user;
        ctx.locale = locale;
        ctx.content_locales = self.config.content_locales.clone();
        if let Some(ref cfg) = self.ability_configurer {
            cfg(&ctx);
        }
        ctx
    }

    fn match_page(&self, rel: &str) -> Option<PageMatch> {
        let rel = rel.trim_matches('/');
        let rel_segs: Vec<&str> = if rel.is_empty() {
            Vec::new()
        } else {
            rel.split('/').collect()
        };

        // Best match scored by (matched_seg_count, static_seg_count), highest wins.
        let mut best: Option<((usize, usize), PageMatch)> = None;

        for page in &self.pages {
            let p = page.path().trim_matches('/');
            if p.is_empty() {
                if rel_segs.is_empty() {
                    return Some((Arc::clone(page), HashMap::new(), String::new(), Vec::new()));
                }
                if let Some(rest) = rel.strip_prefix("_index/") {
                    let segs = rest.split('/').map(String::from).collect();
                    best = Some((
                        (0, 1),
                        (Arc::clone(page), HashMap::new(), String::new(), segs),
                    ));
                } else if best.is_none() && is_endpoint_root(rel_segs[0]) {
                    let segs = rel_segs.iter().map(|s| (*s).to_string()).collect();
                    best = Some((
                        (0, 0),
                        (Arc::clone(page), HashMap::new(), String::new(), segs),
                    ));
                }
                continue;
            }

            let pat_segs: Vec<&str> = p.split('/').collect();
            if rel_segs.len() < pat_segs.len() {
                continue;
            }

            let mut params = HashMap::new();
            let mut static_count = 0usize;
            let mut matched = true;
            for (pat, actual) in pat_segs.iter().zip(rel_segs.iter()) {
                if let Some(name) = pat.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                    params.insert(name.to_string(), (*actual).to_string());
                } else if pat == actual {
                    static_count += 1;
                } else {
                    matched = false;
                    break;
                }
            }
            if !matched {
                continue;
            }

            let rest: Vec<String> = rel_segs[pat_segs.len()..]
                .iter()
                .map(|s| (*s).to_string())
                .collect();
            if !rest.is_empty() && !is_endpoint_root(&rest[0]) {
                continue;
            }

            let score = (pat_segs.len(), static_count);
            let matched_slug = rel_segs[..pat_segs.len()].join("/");
            if best.as_ref().map(|(s, ..)| score > *s).unwrap_or(true) {
                best = Some((score, (Arc::clone(page), params, matched_slug, rest)));
            }
        }

        best.map(|(_, found)| found)
    }

    fn navigation(&self, ctx: &RenderContext) -> Vec<NavItem> {
        let mut pages: Vec<&Arc<dyn Page>> = self
            .pages
            .iter()
            .filter(|p| p.in_nav() && p.can_view(ctx))
            .collect();
        pages.sort_by_key(|p| p.nav_sort());

        let prefix = self.config.prefix.trim_end_matches('/');
        let mut items: Vec<NavItem> = pages
            .into_iter()
            .map(|p| {
                let slug = p.path().trim_matches('/');
                let href = if slug.is_empty() {
                    if prefix.is_empty() {
                        "/".into()
                    } else {
                        prefix.to_string()
                    }
                } else {
                    format!("{prefix}/{slug}")
                };
                NavItem {
                    label: p.title().to_string(),
                    href,
                    icon: p.icon().map(String::from),
                    group: p.nav_group().map(String::from),
                    badge: p.nav_badge(),
                }
            })
            .collect();
        items.extend(self.config.extra_nav.clone());
        items
    }

    fn navigation_groups(&self, ctx: &RenderContext) -> Vec<Value> {
        let items = self.navigation(ctx);
        let mut order: Vec<String> = Vec::new();
        let mut grouped: HashMap<String, Vec<Value>> = HashMap::new();

        for (idx, item) in items.into_iter().enumerate() {
            let key = item.group.clone().unwrap_or_default();
            if !grouped.contains_key(&key) {
                order.push(key.clone());
            }
            let mut wire = Map::new();
            wire.insert("label".into(), Value::String(item.label));
            wire.insert("href".into(), Value::String(item.href));
            wire.insert("order".into(), Value::Number((idx as i64).into()));
            if let Some(icon) = item.icon {
                wire.insert("icon".into(), Value::String(icon));
            }
            if let Some(badge) = item.badge {
                wire.insert("badge".into(), Value::String(badge));
            }
            grouped.entry(key).or_default().push(Value::Object(wire));
        }

        // Ungrouped ("") first, then declared groups in first-seen order
        order.sort_by_key(|k| if k.is_empty() { 0 } else { 1 });

        order
            .into_iter()
            .map(|key| {
                let group_label = if key.is_empty() {
                    Value::Null
                } else {
                    Value::String(key.clone())
                };
                let group_items = grouped.remove(&key).unwrap_or_default();
                json!({
                    "key": key,
                    "group": group_label,
                    "items": group_items,
                })
            })
            .collect()
    }

    fn serialize_chrome(&self) -> Value {
        let Some(ref chrome) = self.config.chrome else {
            return Value::Null;
        };
        let s = S::new();
        let header = chrome
            .header(&s)
            .map(|n| {
                let v = n.to_value();
                assert_no_server_actions_in_chrome(&v, "header");
                v
            })
            .unwrap_or(Value::Null);
        let sidebar = chrome
            .sidebar(&s)
            .map(|n| {
                let v = n.to_value();
                assert_no_server_actions_in_chrome(&v, "sidebar");
                v
            })
            .unwrap_or(Value::Null);
        let footer = chrome
            .footer(&s)
            .map(|n| {
                let v = n.to_value();
                assert_no_server_actions_in_chrome(&v, "footer");
                v
            })
            .unwrap_or(Value::Null);
        json!({
            "header": header,
            "sidebar": sidebar,
            "footer": footer,
        })
    }

    /// Props every panel page shares: chrome (`tbtop`), panel, navigation, auth, flash.
    fn shared_props(&self, ctx: &RenderContext, req: &AdminRequest) -> Map<String, Value> {
        let env_wire = self
            .config
            .environment
            .as_ref()
            .map(|e| json!({ "label": e.label, "color": e.color }))
            .unwrap_or(Value::Null);

        let tbtop = json!({
            "panel": self.config.id,
            "user": ctx.user.as_ref().map(AuthUser::to_value),
            "nav": self.navigation_groups(ctx),
            "userMenuItems": self.config.user_menu_items,
            "chrome": self.serialize_chrome(),
            "brand": self.config.brand.name,
            "brandLogo": self.config.brand.logo,
            "favicon": self.config.brand.favicon,
            "navigation": self.config.appearance.layout,
            "appearance": self.config.appearance.to_wire_value(),
            "environment": env_wire,
            "prefix": self.config.prefix,
            "apiBase": format!("{}/api", self.config.prefix.trim_end_matches('/')),
            "locale": ctx.locale,
            "locales": self.config.locales,
            "messages": {},
            "contentLocales": self.config.content_locales,
            "defaultContentLocale": self.config.default_locale,
            "notifications": { "pollInterval": 30000 },
            "palette": { "hotkey": "mod+k" },
        });

        let mut props = Map::new();
        props.insert("tbtop".into(), tbtop);
        props.insert("panel".into(), self.config.to_prop_value());
        props.insert("navigation".into(), json!(self.navigation(ctx)));
        props.insert(
            "auth".into(),
            json!({ "user": ctx.user.as_ref().map(AuthUser::to_value) }),
        );
        props.insert("locale".into(), json!(ctx.locale));
        props.insert("errors".into(), Value::Object(req.flash.errors.clone()));
        props.insert("flash".into(), json!({ "effects": req.flash.effects }));
        props
    }

    fn render_page(
        &self,
        page: &dyn Page,
        matched_slug: &str,
        s: &S,
        structure: Value,
        ctx: &RenderContext,
        req: &AdminRequest,
    ) -> AdminResponse {
        let mut form_data = Map::new();
        if let Ok(forms) = s.registry.forms.read() {
            for (name, form) in forms.iter() {
                form_data.insert(name.clone(), Value::Object(form.record.clone()));
            }
        }

        let params_map: Map<String, Value> = ctx
            .params
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect();

        let mut props = Map::new();
        props.insert("slug".into(), json!(matched_slug));
        props.insert("title".into(), json!(page.title()));
        props.insert("layout".into(), json!(page.layout()));
        props.insert("structure".into(), structure);
        props.insert("data".into(), Value::Object(form_data));
        props.insert("params".into(), Value::Object(params_map));
        props.insert(
            "page".into(),
            json!({ "title": page.title(), "path": matched_slug }),
        );
        props.extend(self.shared_props(ctx, req));

        self.respond_page(
            &self.config.inertia_component,
            page.title(),
            props,
            ctx,
            req,
        )
    }

    /// The panel's 404: Inertia page `admin/error` inside the chrome, or JSON for JSON clients.
    fn render_not_found(&self, ctx: &RenderContext, req: &AdminRequest) -> AdminResponse {
        let message = "The page you are looking for could not be found.";
        if req.wants_json() {
            return AdminResponse::json(404, json!({ "message": "Not Found" }));
        }
        let mut props = Map::new();
        props.insert("status".into(), json!(404));
        props.insert("title".into(), json!("Not Found"));
        props.insert("message".into(), json!(message));
        props.extend(self.shared_props(ctx, req));
        self.respond_page("admin/error", "Not Found", props, ctx, req)
            .with_status(404)
    }

    fn respond_page(
        &self,
        component: &str,
        title: &str,
        props: Map<String, Value>,
        ctx: &RenderContext,
        req: &AdminRequest,
    ) -> AdminResponse {
        let page_object = json!({
            "component": component,
            "url": req.path,
            "version": self.config.inertia_version,
            "props": props,
        });

        if req.is_inertia() {
            return AdminResponse::inertia(page_object);
        }

        let json_payload = match serde_json::to_string(&page_object) {
            Ok(payload) => payload.replace('<', "\\u003c"),
            Err(err) => return AdminResponse::from_error(AdminError::internal(err)),
        };
        let title = escape_html(title);
        let brand = escape_html(&self.config.brand.name);
        let head_extra = self.config.head_html.as_deref().unwrap_or("");
        let style_class = self.config.appearance.style_preset_class();
        let default_theme = &self.config.appearance.default_theme;
        let theme_script = if self.config.appearance.dark_mode {
            format!(
                "<script>(function(){{\
                var m=document.cookie.match(/(?:^|;\\s*)tbtop_theme=([^;]*)/);\
                var t=m?m[1]:\"{default_theme}\";\
                var d=t==='dark'||(t==='system'&&window.matchMedia('(prefers-color-scheme: dark)').matches);\
                document.documentElement.classList.toggle('dark',d);\
                }})();</script>"
            )
        } else {
            String::new()
        };

        let html = format!(
            "<!DOCTYPE html><html lang=\"{}\" class=\"{style_class}\">\
             <head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
             {theme_script}<title>{title} — {brand}</title>{head_extra}</head>\
             <body class=\"font-sans antialiased\">\
             <script data-page=\"app\" type=\"application/json\">{json_payload}</script>\
             <div id=\"app\"></div>\
             </body></html>",
            ctx.locale.replace('_', "-")
        );
        AdminResponse::html(html)
    }

    async fn handle_media_endpoint(&self, sub: &str, req: &AdminRequest) -> AdminResponse {
        let Some(media) = self.media.as_deref() else {
            tracing::warn!("media request without a MediaLibrary: call TabletopAdmin::media()");
            return AdminResponse::json(404, json!({ "message": "Media library is not enabled." }));
        };
        let segs: Vec<&str> = if sub.is_empty() {
            Vec::new()
        } else {
            sub.split('/').collect()
        };
        let body_map = req
            .body
            .as_ref()
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let not_found = || AdminResponse::json(404, json!({ "message": "Media not found." }));
        let folder_not_found =
            || AdminResponse::json(404, json!({ "message": "Folder not found." }));
        let int_field = |key: &str| {
            body_map.get(key).and_then(|v| match v {
                Value::Number(n) => n.as_i64(),
                Value::String(s) => s.parse().ok(),
                _ => None,
            })
        };

        match (req.method.as_str(), segs.as_slice()) {
            ("GET", []) => {
                let query = MediaListQuery {
                    folder_id: req
                        .query
                        .get("folder")
                        .filter(|s| !s.is_empty())
                        .and_then(|s| s.parse::<i64>().ok()),
                    search: req.query.get("search").cloned(),
                    sort: req
                        .query
                        .get("sort")
                        .cloned()
                        .unwrap_or_else(|| "created_at".into()),
                    dir: req
                        .query
                        .get("dir")
                        .cloned()
                        .unwrap_or_else(|| "desc".into()),
                    page: req
                        .query
                        .get("page")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(1),
                    per_page: req
                        .query
                        .get("perPage")
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(24)
                        .clamp(1, 200),
                };
                AdminResponse::json_of(200, &media.list(&query).await)
            }
            ("POST", ["upload"]) => {
                let Some(file) = req.file.clone() else {
                    return AdminResponse::json(
                        422,
                        json!({ "message": "The file field is required.", "errors": { "file": ["The file field is required."] } }),
                    );
                };
                let name = safe_file_name(&file.filename);
                let url = format!("/storage/media/{name}");
                let size = file.bytes.len() as u64;
                let item = media
                    .create_item(name, file.content_type, size, url, int_field("folderId"))
                    .await;
                media.store_bytes(item.id, file.bytes).await;
                AdminResponse::json_of(201, &item)
            }
            ("POST", ["import-url"]) => {
                let Some(url) = body_map
                    .get("url")
                    .and_then(Value::as_str)
                    .and_then(|u| url::Url::parse(u).ok())
                    .filter(|u| matches!(u.scheme(), "http" | "https"))
                else {
                    return AdminResponse::json(
                        422,
                        json!({ "message": "Invalid URL.", "errors": { "url": ["Must be a valid http(s) URL."] } }),
                    );
                };
                let name = body_map
                    .get("name")
                    .and_then(Value::as_str)
                    .map(safe_file_name)
                    .unwrap_or_else(|| {
                        safe_file_name(
                            url.path_segments()
                                .and_then(|mut segs| segs.next_back())
                                .filter(|s| !s.is_empty())
                                .unwrap_or("imported.bin"),
                        )
                    });
                let mime = mime_guess::from_path(&name)
                    .first_or_octet_stream()
                    .essence_str()
                    .to_string();
                let item = media
                    .create_item(name, mime, 0, url.to_string(), int_field("folderId"))
                    .await;
                AdminResponse::json_of(201, &item)
            }
            ("GET", [id_str, "download"]) => {
                let Ok(id) = id_str.parse::<i64>() else {
                    return not_found();
                };
                let Some(item) = media.get(id).await else {
                    return not_found();
                };
                match media.get_bytes(id).await {
                    Some(bytes) => AdminResponse::bytes(item.mime, Some(&item.name), bytes)
                        .with_header("x-content-type-options", "nosniff"),
                    None => not_found(),
                }
            }
            ("POST", [id_str, "replace"]) => {
                let Ok(id) = id_str.parse::<i64>() else {
                    return not_found();
                };
                let Some(file) = req.file.clone() else {
                    return AdminResponse::json(
                        422,
                        json!({ "message": "The file field is required.", "errors": { "file": ["The file field is required."] } }),
                    );
                };
                let name = safe_file_name(&file.filename);
                match media
                    .replace_item(id, name, file.content_type, file.bytes)
                    .await
                {
                    Some(item) => AdminResponse::json_of(200, &item),
                    None => not_found(),
                }
            }
            ("GET", ["folders"]) => {
                let parent = req.query.get("parent").and_then(|s| s.parse::<i64>().ok());
                AdminResponse::json_of(200, &media.list_folders(parent).await)
            }
            ("POST", ["folders"]) => {
                let name = body_map
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Untitled")
                    .to_string();
                let parent_id = int_field("parentId").or_else(|| int_field("parent_id"));
                AdminResponse::json_of(201, &media.create_folder(name, parent_id).await)
            }
            ("PATCH", ["folders", id_str]) => {
                let Ok(id) = id_str.parse::<i64>() else {
                    return folder_not_found();
                };
                let name = body_map
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Untitled")
                    .to_string();
                match media.update_folder(id, name).await {
                    Some(f) => AdminResponse::json_of(200, &f),
                    None => folder_not_found(),
                }
            }
            ("DELETE", ["folders", id_str]) => match id_str.parse::<i64>() {
                Ok(id) if media.delete_folder(id).await => AdminResponse::no_content(),
                _ => folder_not_found(),
            },
            ("GET", [id_str]) => match id_str.parse::<i64>() {
                Ok(id) => match media.get(id).await {
                    Some(item) => AdminResponse::json_of(200, &item),
                    None => not_found(),
                },
                Err(_) => not_found(),
            },
            ("PATCH", [id_str]) => match id_str.parse::<i64>() {
                Ok(id) => match media.update_item(id, &body_map).await {
                    Some(item) => AdminResponse::json_of(200, &item),
                    None => not_found(),
                },
                Err(_) => not_found(),
            },
            ("DELETE", [id_str]) => match id_str.parse::<i64>() {
                Ok(id) if media.delete_item(id).await => AdminResponse::no_content(),
                _ => not_found(),
            },
            _ => AdminResponse::json(404, json!({ "message": "Media endpoint not found." })),
        }
    }

    /// `{prefix}/api/notifications/*` — `{data, unreadCount}` and `204` mutations.
    async fn handle_notifications(
        &self,
        sub: &str,
        req: &AdminRequest,
        user: Option<&AuthUser>,
    ) -> AdminResponse {
        let Some(store) = self.notifications.as_deref() else {
            return AdminResponse::json(
                404,
                json!({ "message": "Notifications are not enabled." }),
            );
        };
        let segs: Vec<&str> = sub.split('/').filter(|s| !s.is_empty()).collect();
        match (req.method.as_str(), segs.as_slice()) {
            ("GET", []) => {
                let items = store.list(user).await;
                let unread = items.iter().filter(|n| !n.read).count();
                match serde_json::to_value(&items) {
                    Ok(data) => {
                        AdminResponse::json(200, json!({ "data": data, "unreadCount": unread }))
                    }
                    Err(err) => AdminResponse::from_error(AdminError::internal(err)),
                }
            }
            ("POST", [id, "read"]) => {
                store.mark_read(user, Some(*id)).await;
                AdminResponse::no_content()
            }
            ("DELETE", []) => {
                store.clear(user).await;
                AdminResponse::no_content()
            }
            ("DELETE", [id]) => {
                store.delete(user, id).await;
                AdminResponse::no_content()
            }
            _ => AdminResponse::json(
                404,
                json!({ "message": "Notification endpoint not found." }),
            ),
        }
    }

    /// `POST {prefix}/locale` and `POST {prefix}/logout`.
    async fn handle_panel_endpoint(&self, sub: &str, req: &AdminRequest) -> AdminResponse {
        let back = || {
            req.header("referer")
                .map(String::from)
                .unwrap_or_else(|| self.config.prefix.clone())
        };
        match sub {
            "logout" => {
                if let Some(auth) = &req.auth
                    && let Err(err) = auth.logout().await
                {
                    return AdminResponse::from_error(err);
                }
                if let Some(ref handler) = self.logout_handler {
                    handler(req);
                }
                AdminResponse::redirect(self.config.prefix.clone())
            }
            "locale" => {
                let locale = req
                    .body
                    .as_ref()
                    .and_then(|b| b.get("locale"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if !self.config.locales.iter().any(|l| l == locale) {
                    let errors = json!({ "locale": ["Unsupported locale."] });
                    if req.wants_json() {
                        return AdminResponse::json(
                            422,
                            json!({ "message": "Unsupported locale.", "errors": errors }),
                        );
                    }
                    let flash = Flash {
                        effects: Vec::new(),
                        errors: errors.as_object().cloned().unwrap_or_default(),
                    };
                    return AdminResponse::redirect(back()).with_flash(flash);
                }
                let mut res = AdminResponse::redirect(back());
                res.locale = Some(locale.to_string());
                res
            }
            _ => AdminResponse::json(404, json!({ "message": "Panel endpoint not found." })),
        }
    }

    async fn handle_page_endpoint(
        &self,
        s: &S,
        page_slug: &str,
        segs: &[String],
        req: &AdminRequest,
        ctx: &RenderContext,
    ) -> AdminResponse {
        let method = req.method.as_str();
        let body_map = req
            .body
            .as_ref()
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();

        match (
            method,
            segs.iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .as_slice(),
        ) {
            // POST .../form/<name> or POST .../forms/<name>
            ("POST", ["form", form_name]) | ("POST", ["forms", form_name]) => {
                let form = {
                    let guard = s.registry.forms.read().expect("forms lock");
                    guard.get(*form_name).cloned()
                };
                let Some(form) = form else {
                    return AdminResponse::json(404, json!({ "message": "Form not found." }));
                };
                let rules = form.field_rule_entries();
                let validated = match self.validator().validate(&body_map, &rules).await {
                    Ok(validated) => validated,
                    Err(failure) => return self.form_failed(req, failure.into()),
                };
                let Some(handler) = form.submit_handler else {
                    return AdminResponse::json(200, json!({ "effects": [] }));
                };
                let submit_ctx = FormSubmitCtx {
                    data: validated,
                    user: ctx.user.clone(),
                };
                match handler(submit_ctx).await {
                    Ok(effects) => self.form_succeeded(req, effects.to_value()),
                    Err(err) => self.form_failed(req, err),
                }
            }

            // POST .../action/<name> or POST .../actions/<name>
            ("POST", ["action", action_name]) | ("POST", ["actions", action_name]) => {
                let action = {
                    let guard = s.registry.actions.read().expect("actions lock");
                    guard.get(*action_name).cloned()
                };
                let Some(action) = action else {
                    return AdminResponse::json(404, json!({ "message": "Action not found." }));
                };
                if let Some((ref ability, ref args)) = action.ability
                    && !ctx.allows(ability, args)
                {
                    return AdminResponse::json(403, json!({ "message": "Forbidden." }));
                }
                let payload = unwrap_payload(&body_map);
                let mut form_data = payload
                    .get("form")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                let row = payload.get("row").and_then(Value::as_object).cloned();
                let selection = payload
                    .get("selection")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();

                // Narrow the form payload to its declared keys: validated, or as-is (normalized)
                // when the action is marked without_validation.
                if let Some(form_name) = payload
                    .get("formName")
                    .or_else(|| body_map.get("formName"))
                    .and_then(Value::as_str)
                {
                    let form = s
                        .registry
                        .forms
                        .read()
                        .expect("forms lock")
                        .get(form_name)
                        .cloned();
                    if let Some(form) = form {
                        let rules = form.field_rule_entries();
                        form_data = if action.skip_validation {
                            self.validator().declared_only(&form_data, &rules)
                        } else {
                            match self.validator().validate(&form_data, &rules).await {
                                Ok(validated) => validated,
                                Err(failure) => return AdminResponse::from_error(failure.into()),
                            }
                        };
                    }
                }

                let Some(handler) = action.handler else {
                    return AdminResponse::json(200, json!({ "effects": [] }));
                };
                let act_ctx = ActionCtx {
                    form: form_data,
                    row,
                    selection,
                    user: ctx.user.clone(),
                };
                match handler(act_ctx).await {
                    Ok(effects) => {
                        AdminResponse::json(200, json!({ "effects": effects.to_value() }))
                    }
                    Err(err) => AdminResponse::from_error(err),
                }
            }

            // POST .../modal/<name>/query or POST .../actions/<name>/data
            ("POST", ["modal", action_name, "query"])
            | ("POST", ["actions", action_name, "data"]) => {
                let action = {
                    let guard = s.registry.actions.read().expect("actions lock");
                    guard.get(*action_name).cloned()
                };
                let Some(action) = action else {
                    return AdminResponse::json(
                        404,
                        json!({ "message": "Modal action not found." }),
                    );
                };
                let Some(q) = action.modal_query else {
                    return AdminResponse::json(200, json!({ "data": {} }));
                };
                let payload = unwrap_payload(&body_map);
                let act_ctx = ActionCtx {
                    form: payload
                        .get("form")
                        .and_then(Value::as_object)
                        .cloned()
                        .unwrap_or_default(),
                    row: payload.get("row").and_then(Value::as_object).cloned(),
                    selection: payload
                        .get("selection")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default(),
                    user: ctx.user.clone(),
                };
                match q(act_ctx).await {
                    Ok(data) => AdminResponse::json(200, json!({ "data": data })),
                    Err(err) => AdminResponse::from_error(err),
                }
            }

            // GET .../table/<name> (flat) or GET .../tables/<name> (`@tbtop/inertia-admin` `{ data: TablePage }`)
            ("GET", ["table", table_name]) => {
                self.handle_table_query(s, table_name, req, false).await
            }
            ("GET", ["tables", table_name]) => {
                self.handle_table_query(s, table_name, req, true).await
            }

            // PATCH .../table/<name>/inline or POST .../cells/<table>/<column>
            ("PATCH", ["table", table_name, "inline"]) => {
                let payload = unwrap_payload(&body_map);
                self.handle_table_inline(s, table_name, payload).await
            }
            ("POST", ["cells", table_name, column]) => {
                let mut patched = unwrap_payload(&body_map).clone();
                patched.insert("column".into(), Value::String((*column).to_string()));
                self.handle_table_inline(s, table_name, &patched).await
            }

            // POST .../table/<name>/reorder or POST .../tables/<name>/reorder
            ("POST", ["table", table_name, "reorder"])
            | ("POST", ["tables", table_name, "reorder"]) => {
                let table = s
                    .registry
                    .tables
                    .read()
                    .expect("tables lock")
                    .get(*table_name)
                    .cloned();
                let Some(table) = table else {
                    return AdminResponse::json(404, json!({ "message": "Table not found." }));
                };
                let Some(col) = table.reorder_column else {
                    return AdminResponse::json(
                        422,
                        json!({ "message": "Table is not reorderable." }),
                    );
                };
                let ids = body_map
                    .get("ids")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let source = table.table_source.as_deref().unwrap_or(&table.name);
                let driver = match self.query_driver() {
                    Ok(d) => d,
                    Err(err) => return AdminResponse::from_error(err),
                };
                match driver.reorder(source, &col, &ids).await {
                    Ok(()) => AdminResponse::json(
                        200,
                        json!({ "effects": Effects::make().refresh_table(&table.name).to_value() }),
                    ),
                    Err(err) => AdminResponse::from_error(err.into()),
                }
            }

            // GET .../table/<name>/export or GET .../tables/<name>/export/<action>
            ("GET", ["tables", table_name, "export", action_name]) => {
                self.handle_table_export(s, table_name, action_name, req)
                    .await
            }

            // POST .../tables/<table>/filters/<filter>/options (P0 #6)
            ("POST", ["tables", table_name, "filters", filter_name, "options"]) => {
                let field = s
                    .registry
                    .tables
                    .read()
                    .expect("tables lock")
                    .get(*table_name)
                    .and_then(|t| t.filters.iter().find(|f| f.name == *filter_name).cloned())
                    .or_else(|| {
                        s.registry
                            .fields
                            .read()
                            .expect("fields lock")
                            .get(*filter_name)
                            .cloned()
                    });
                let Some(field) = field else {
                    return AdminResponse::json(
                        404,
                        json!({ "message": "Filter field not found." }),
                    );
                };
                self.handle_field_options(field, req, &body_map).await
            }

            // GET .../field/<name>/options or POST .../select-options/<name> or POST .../relation-search/<name>
            ("GET", ["field", field_name, "options"])
            | ("POST", ["select-options", field_name])
            | ("POST", ["relation-search", field_name]) => {
                let field = s
                    .registry
                    .fields
                    .read()
                    .expect("fields lock")
                    .get(*field_name)
                    .cloned();
                let Some(field) = field else {
                    return AdminResponse::json(404, json!({ "message": "Field not found." }));
                };
                self.handle_field_options(field, req, &body_map).await
            }

            // POST .../field/<name>/create or POST .../select-create/<name>
            ("POST", ["field", field_name, "create"])
            | ("POST", ["select-create", field_name])
            | ("POST", ["relation-create", field_name]) => {
                let field = s
                    .registry
                    .fields
                    .read()
                    .expect("fields lock")
                    .get(*field_name)
                    .cloned();
                let Some(field) = field else {
                    return AdminResponse::json(404, json!({ "message": "Field not found." }));
                };
                let rules = rule_entries_of(&field.create_fields);
                let validated = match self.validator().validate(&body_map, &rules).await {
                    Ok(validated) => validated,
                    Err(failure) => return AdminResponse::from_error(failure.into()),
                };
                let Some(handler) = field.create_handler else {
                    return AdminResponse::json(
                        400,
                        json!({ "message": "Field is not creatable." }),
                    );
                };
                let option = handler(validated).await;
                AdminResponse::json(200, option)
            }

            // POST .../field/<name>/disabled-ranges or POST .../daterange-ranges/<name>
            ("POST", ["field", field_name, "disabled-ranges"])
            | ("POST", ["daterange-ranges", field_name]) => {
                let field = s
                    .registry
                    .fields
                    .read()
                    .expect("fields lock")
                    .get(*field_name)
                    .cloned();
                let Some(field) = field else {
                    return AdminResponse::json(404, json!({ "message": "Field not found." }));
                };
                let ranges: Vec<Value> = field
                    .disabled_ranges_fn
                    .map(|f| f(&body_map).into_iter().map(|r| r.to_value()).collect())
                    .unwrap_or_default();
                AdminResponse::json(200, json!({ "ranges": ranges }))
            }

            // POST .../live-region/<name>
            ("POST", ["live-region", region_name]) => {
                let region = s
                    .registry
                    .live_regions
                    .read()
                    .expect("live_regions lock")
                    .get(*region_name)
                    .cloned();
                let Some(region) = region else {
                    return AdminResponse::json(
                        404,
                        json!({ "message": "Live region not found." }),
                    );
                };
                let nodes = region.render_nodes(&body_map);
                AdminResponse::json(200, json!({ "nodes": nodes }))
            }

            // GET .../data/<name> (unified chart/stat endpoint for `@tbtop/inertia-admin`)
            ("GET", ["data", name]) => {
                let chart = s
                    .registry
                    .charts
                    .read()
                    .expect("charts lock")
                    .get(*name)
                    .cloned();
                if let Some(chart) = chart {
                    let params = query_to_map(&req.query);
                    let data = match chart.query_fn {
                        Some(f) => f(params).await,
                        None => Value::Null,
                    };
                    return AdminResponse::json(200, json!({ "data": data }));
                }
                let stat = s
                    .registry
                    .stats
                    .read()
                    .expect("stats lock")
                    .get(*name)
                    .cloned();
                if let Some(stat) = stat {
                    let params = query_to_map(&req.query);
                    let value = match stat.value_fn {
                        Some(f) => f(params).await,
                        None => Value::Null,
                    };
                    return AdminResponse::json(200, json!({ "data": value }));
                }
                AdminResponse::json(404, json!({ "message": "Data source not found." }))
            }

            // GET .../stat/<label>
            ("GET", ["stat", label]) => {
                let stat = s
                    .registry
                    .stats
                    .read()
                    .expect("stats lock")
                    .get(*label)
                    .cloned();
                let Some(stat) = stat else {
                    return AdminResponse::json(404, json!({ "message": "Stat not found." }));
                };
                let params = query_to_map(&req.query);
                let value = match stat.value_fn {
                    Some(f) => f(params).await,
                    None => Value::Null,
                };
                AdminResponse::json(200, json!({ "value": value }))
            }

            // GET .../chart/<name>
            ("GET", ["chart", name]) => {
                let chart = s
                    .registry
                    .charts
                    .read()
                    .expect("charts lock")
                    .get(*name)
                    .cloned();
                let Some(chart) = chart else {
                    return AdminResponse::json(404, json!({ "message": "Chart not found." }));
                };
                let params = query_to_map(&req.query);
                let data = match chart.query_fn {
                    Some(f) => f(params).await,
                    None => Value::Array(Vec::new()),
                };
                AdminResponse::json(200, json!({ "data": data }))
            }

            // POST .../uploads/<field> (multipart `file`)
            ("POST", ["uploads", field_name]) => {
                self.handle_upload(s, page_slug, field_name, req).await
            }

            // GET .../uploads/<field>/view?path=…&expires=…&signature=… (signed private viewer)
            ("GET", ["uploads", field_name, "view"]) => {
                self.handle_upload_view(s, field_name, req).await
            }

            _ => AdminResponse::json(404, json!({ "message": "Endpoint not found." })),
        }
    }

    async fn handle_field_options(
        &self,
        field: crate::dsl::FieldBuilder,
        req: &AdminRequest,
        body_map: &Map<String, Value>,
    ) -> AdminResponse {
        let search = body_map
            .get("search")
            .and_then(Value::as_str)
            .or_else(|| req.query.get("search").map(String::as_str))
            .unwrap_or("")
            .to_string();
        let mut deps = body_map
            .get("deps")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        for (k, v) in &req.query {
            if let Some(dep) = k.strip_prefix("deps.") {
                deps.insert(dep.to_string(), Value::String(v.clone()));
            }
        }

        // Single-value hydration: `{ value, deps }` -> `{ option }`
        if let Some(val) = body_map.get("value") {
            let hydrated = if let Some(ref load) = field.options_load {
                load(vec![val.clone()], deps.clone()).await
            } else if let Some(ref q) = field.options_query {
                let needle = match val {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                q(String::new(), deps.clone())
                    .await
                    .into_iter()
                    .filter(|o| o.value == needle)
                    .collect()
            } else {
                Vec::new()
            };
            let option = hydrated.into_iter().next().map(|o| o.to_value());
            return AdminResponse::json(200, json!({ "option": option }));
        }

        // Multi-value hydration: `{ values, deps }` -> `{ options }`
        if let Some(vals) = body_map.get("values").and_then(Value::as_array) {
            let hydrated = if let Some(ref load) = field.options_load {
                load(vals.clone(), deps.clone()).await
            } else if let Some(ref q) = field.options_query {
                let needles: Vec<String> = vals
                    .iter()
                    .map(|v| match v {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    })
                    .collect();
                q(String::new(), deps.clone())
                    .await
                    .into_iter()
                    .filter(|o| needles.contains(&o.value))
                    .collect()
            } else {
                Vec::new()
            };
            let options: Vec<Value> = hydrated.into_iter().map(|o| o.to_value()).collect();
            return AdminResponse::json(200, json!({ "options": options }));
        }

        let options: Vec<Value> = match field.options_query {
            Some(q) => q(search, deps)
                .await
                .into_iter()
                .map(|o| o.to_value())
                .collect(),
            None => Vec::new(),
        };
        AdminResponse::json(200, json!({ "options": options }))
    }

    async fn handle_table_query(
        &self,
        s: &S,
        table_name: &str,
        req: &AdminRequest,
        envelope: bool,
    ) -> AdminResponse {
        let table = s
            .registry
            .tables
            .read()
            .expect("tables lock")
            .get(table_name)
            .cloned();
        let Some(table) = table else {
            return AdminResponse::json(404, json!({ "message": "Table not found." }));
        };

        let source = table.table_source.as_deref().unwrap_or(&table.name);
        let mut tq = build_table_query(&table, &req.query);

        // Apply active tab filter
        if let Some(active_tab) = req.query.get("tab")
            && let Some(tab) = table.tabs.iter().find(|t| &t.name == active_tab)
            && let Some((ref field, ref val)) = tab.filter_field
        {
            tq.clauses.push(Clause::Eq {
                field: field.clone(),
                value: val.clone(),
            });
        }

        let driver = match self.query_driver() {
            Ok(d) => d,
            Err(err) => return AdminResponse::from_error(err),
        };
        let res = match driver.query(source, &tq).await {
            Ok(r) => r,
            Err(err) => return AdminResponse::from_error(err.into()),
        };

        // Enrich rows with recordUrl and column link hrefs
        let mut rows = res.rows;
        for row in &mut rows {
            if let Some(ref url_fn) = table.record_url_fn {
                row.insert("_recordUrl".into(), url_fn(row));
            }
            for col in &table.columns {
                if let Some(ref link_fn) = col.link_fn {
                    row.insert(format!("_link_{}", col.name), link_fn(row));
                }
            }
        }

        // Compute summaries
        let mut summaries = Map::new();
        for col in &table.columns {
            if col.summaries.is_empty() {
                continue;
            }
            let mut col_sums = Vec::new();
            for sum in &col.summaries {
                let val = if let Some(ref custom) = sum.custom_fn {
                    custom(&rows)
                } else {
                    summary_value(driver, source, &tq, sum.kind.as_str(), &col.name).await
                };
                if envelope {
                    col_sums.push(val);
                } else {
                    col_sums.push(json!({
                        "type": sum.kind,
                        "label": sum.label,
                        "value": val,
                    }));
                }
            }
            summaries.insert(col.name.clone(), Value::Array(col_sums));
        }

        // Compute tab counts
        let mut tab_counts = Map::new();
        for tab in &table.tabs {
            if tab.show_count {
                let mut tab_q = TableQuery::new();
                if let Some((ref field, ref val)) = tab.filter_field {
                    tab_q.clauses.push(Clause::Eq {
                        field: field.clone(),
                        value: val.clone(),
                    });
                }
                match driver.count(source, &tab_q).await {
                    Ok(cnt) => {
                        tab_counts.insert(tab.name.clone(), Value::from(cnt));
                    }
                    Err(err) => return AdminResponse::from_error(err.into()),
                }
            }
        }

        if envelope {
            let mut page_payload = Map::new();
            page_payload.insert("data".into(), json!(rows));
            page_payload.insert("total".into(), json!(res.total));
            page_payload.insert("page".into(), json!(tq.page));
            page_payload.insert("perPage".into(), json!(tq.per_page));
            if !tab_counts.is_empty() {
                page_payload.insert("tabCounts".into(), Value::Object(tab_counts));
            }
            if !summaries.is_empty() {
                page_payload.insert("summaries".into(), Value::Object(summaries));
            }
            return AdminResponse::json(200, json!({ "data": Value::Object(page_payload) }));
        }

        AdminResponse::json(
            200,
            json!({
                "rows": rows,
                "total": res.total,
                "page": tq.page,
                "perPage": tq.per_page,
                "summaries": summaries,
                "tabCounts": tab_counts,
            }),
        )
    }

    async fn handle_table_inline(
        &self,
        s: &S,
        table_name: &str,
        body: &Map<String, Value>,
    ) -> AdminResponse {
        let table = s
            .registry
            .tables
            .read()
            .expect("tables lock")
            .get(table_name)
            .cloned();
        let Some(table) = table else {
            return AdminResponse::json(404, json!({ "message": "Table not found." }));
        };

        let Some(id) = body.get("id") else {
            return AdminResponse::json(422, json!({ "message": "Missing row id." }));
        };
        let Some(col_name) = body.get("column").and_then(Value::as_str) else {
            return AdminResponse::json(422, json!({ "message": "Missing column name." }));
        };
        let mut value = body.get("value").cloned().unwrap_or(Value::Null);

        let Some(col) = table.columns.iter().find(|c| c.name == col_name) else {
            return AdminResponse::json(404, json!({ "message": "Column not found." }));
        };
        if col.editable_as.is_none() {
            return AdminResponse::json(403, json!({ "message": "Column is not editable." }));
        }

        if !col.editable_rules.is_empty() {
            let mut data = Map::new();
            data.insert(col_name.to_string(), value.clone());
            let rules = [(col_name.to_string(), col.editable_rules.clone())];
            match self.validator().validate(&data, &rules).await {
                Ok(validated) => value = validated.get(col_name).cloned().unwrap_or(Value::Null),
                Err(failure) => return AdminResponse::from_error(failure.into()),
            }
        }

        let source = table.table_source.as_deref().unwrap_or(&table.name);
        let mut patch = Map::new();
        patch.insert(col_name.to_string(), value.clone());
        let driver = match self.query_driver() {
            Ok(d) => d,
            Err(err) => return AdminResponse::from_error(err),
        };
        if let Err(err) = driver.update_row(source, id, &patch).await {
            return AdminResponse::from_error(err.into());
        }

        let effects = if let Some(ref on_save) = col.on_save_fn {
            match on_save(id.clone(), value).await {
                Ok(Some(e)) => e.to_value(),
                Ok(None) => Value::Array(Vec::new()),
                Err(err) => return AdminResponse::from_error(AdminError::internal_message(err)),
            }
        } else {
            Value::Array(Vec::new())
        };

        AdminResponse::json(200, json!({ "effects": effects }))
    }

    /// `GET …/tables/{table}/export/{action}` — CSV or XLSX of the table's current query.
    async fn handle_table_export(
        &self,
        s: &S,
        table_name: &str,
        action_name: &str,
        req: &AdminRequest,
    ) -> AdminResponse {
        let table = s
            .registry
            .tables
            .read()
            .expect("tables lock")
            .get(table_name)
            .cloned();
        let Some(table) = table else {
            return AdminResponse::json(404, json!({ "message": "Table not found." }));
        };
        let Some(params) = table
            .header_actions
            .iter()
            .chain(&table.bulk_actions)
            .filter(|a| a.name == action_name)
            .find_map(|a| export_params(a.clone().into_node().to_value()))
        else {
            return AdminResponse::json(404, json!({ "message": "Export action not found." }));
        };

        let requested = req.query.get("format").map_or("csv", String::as_str);
        let Some(format) = export::ExportFormat::parse(requested).filter(|f| {
            params
                .formats
                .iter()
                .any(|offered| offered.eq_ignore_ascii_case(f.extension()))
        }) else {
            return AdminResponse::json(
                422,
                json!({ "message": format!("Export format \"{requested}\" is not offered.") }),
            );
        };

        let driver = match self.query_driver() {
            Ok(d) => d,
            Err(err) => return AdminResponse::from_error(err),
        };
        let source = table.table_source.as_deref().unwrap_or(&table.name);
        let mut tq = build_table_query(&table, &req.query);
        let ids: Vec<Value> = req
            .query_values("ids[]")
            .into_iter()
            .map(Value::String)
            .collect();
        if !ids.is_empty() {
            tq.clauses.push(Clause::In {
                field: driver.key_name().to_string(),
                values: ids,
            });
        }
        let total = match driver.count(source, &tq).await {
            Ok(n) => n,
            Err(err) => return AdminResponse::from_error(err.into()),
        };
        if total > params.max_rows {
            return AdminResponse::json(
                422,
                json!({ "message": format!("The export is limited to {} rows; narrow the table first.", params.max_rows) }),
            );
        }
        tq.page = 1;
        tq.per_page = total.max(1);
        let res = match driver.query(source, &tq).await {
            Ok(r) => r,
            Err(err) => return AdminResponse::from_error(err.into()),
        };

        let picked = req.query_values("columns[]");
        let export_cols: Vec<(&str, String)> = table
            .columns
            .iter()
            .filter(|c| picked.is_empty() || picked.iter().any(|p| p == &c.name))
            .filter(|c| {
                c.export_opts
                    .as_ref()
                    .and_then(|e| e.get("on"))
                    .and_then(Value::as_bool)
                    .unwrap_or(true)
            })
            .map(|c| {
                let header = c
                    .export_opts
                    .as_ref()
                    .and_then(|e| e.get("label"))
                    .and_then(Value::as_str)
                    .or(c.label.as_deref())
                    .unwrap_or(&c.name)
                    .to_string();
                (c.name.as_str(), header)
            })
            .collect();
        let headers: Vec<String> = export_cols.iter().map(|(_, h)| h.clone()).collect();
        let rows: Vec<Vec<export::Cell>> = res
            .rows
            .iter()
            .map(|row| {
                export_cols
                    .iter()
                    .map(|(k, _)| export::Cell::from_value(row.get(*k).unwrap_or(&Value::Null)))
                    .collect()
            })
            .collect();

        let bytes = match format {
            export::ExportFormat::Xlsx => {
                export::encode_xlsx(&headers, &rows).map_err(AdminError::internal)
            }
            _ => export::encode_csv(&headers, &rows).map_err(AdminError::internal),
        };
        let bytes = match bytes {
            Ok(b) => b,
            Err(err) => return AdminResponse::from_error(err),
        };
        let stem = params
            .filename
            .unwrap_or_else(|| format!("{table_name}-{}", chrono::Utc::now().format("%Y-%m-%d")));
        let filename = format!("{stem}.{}", format.extension());
        AdminResponse::bytes(format.content_type(), Some(&filename), bytes)
            .with_header("cache-control", "no-store")
            .with_header("x-content-type-options", "nosniff")
    }

    /// `POST …/uploads/{field}` — stores the `file` part in the field's directory.
    async fn handle_upload(
        &self,
        s: &S,
        page_slug: &str,
        field_name: &str,
        req: &AdminRequest,
    ) -> AdminResponse {
        let Some(config) = upload_config(s, field_name) else {
            return AdminResponse::json(
                404,
                json!({ "message": format!("Upload field \"{field_name}\" is not defined on this page.") }),
            );
        };
        let Some(disk) = self.disk.as_deref() else {
            tracing::warn!("upload without a Disk: call TabletopAdmin::disk()");
            return AdminResponse::json(404, json!({ "message": "Uploads are not enabled." }));
        };
        let Some(file) = req.file.as_ref() else {
            return AdminResponse::json(
                422,
                json!({ "message": "The file field is required.", "errors": { "file": ["The file field is required."] } }),
            );
        };
        // Never trust the client's name for the stored path: random stem, sanitized extension.
        let ext = std::path::Path::new(&file.filename)
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| e.chars().all(|c| c.is_ascii_alphanumeric()) && e.len() <= 10)
            .map(|e| format!(".{}", e.to_ascii_lowercase()))
            .unwrap_or_default();
        let path = format!(
            "{}/{}{ext}",
            config.directory,
            uuid::Uuid::new_v4().simple()
        );
        if let Err(err) = disk.put(&path, file.bytes.clone()).await {
            return AdminResponse::from_error(err.into());
        }
        let url = if config.private {
            let Some(signer) = req.signer.as_ref() else {
                return AdminResponse::from_error(AdminError::internal_message(
                    "private uploads need an application key to sign their URLs",
                ));
            };
            signer.sign_upload_view(&self.upload_view_path(page_slug, field_name), &path)
        } else {
            disk.url(&path)
        };
        AdminResponse::json_of(200, &json!({ "data": StoredFile { path, url } }))
    }

    fn upload_view_path(&self, page_slug: &str, field_name: &str) -> String {
        let base = [
            self.config.prefix.trim_end_matches('/'),
            page_slug.trim_matches('/'),
        ]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("/");
        format!("{base}/uploads/{field_name}/view")
    }

    /// `GET …/uploads/{field}/view` — streams a private file behind a signed URL, inside the
    /// field's own directory only.
    async fn handle_upload_view(
        &self,
        s: &S,
        field_name: &str,
        req: &AdminRequest,
    ) -> AdminResponse {
        let forbidden =
            || AdminResponse::json(403, json!({ "message": "This action is unauthorized." }));
        let Some(config) = upload_config(s, field_name).filter(|c| c.private) else {
            return AdminResponse::json(404, json!({ "message": "Not Found" }));
        };
        let path = req.query.get("path").map_or("", String::as_str);
        let Some(signer) = req.signer.as_ref() else {
            return forbidden();
        };
        let url_path = req.path.trim_end_matches('/');
        if let Err(err) = signer.verify_upload_view(
            url_path,
            path,
            req.query.get("expires").map(String::as_str),
            req.query.get("signature").map(String::as_str),
        ) {
            tracing::debug!(%err, path, "refused upload view");
            return forbidden();
        }
        let in_zone = path
            .strip_prefix(&format!("{}/", config.directory))
            .is_some_and(|rest| !rest.is_empty())
            && super::panel::ensure_relative_path(path).is_ok();
        if !in_zone {
            return forbidden();
        }
        let Some(disk) = self.disk.as_deref() else {
            return AdminResponse::json(404, json!({ "message": "Not Found" }));
        };
        match disk.get(path).await {
            Ok(Some(bytes)) => {
                let mime = mime_guess::from_path(path).first_or_octet_stream();
                AdminResponse::bytes(mime.essence_str(), None, bytes)
                    .with_header("x-content-type-options", "nosniff")
            }
            Ok(None) => AdminResponse::json(404, json!({ "message": "File not found." })),
            Err(err) => AdminResponse::from_error(err.into()),
        }
    }

    /// A form submission succeeded: Inertia gets a redirect (the first `redirect` effect, else
    /// back) with the other effects flashed; a JSON client gets `{effects}`.
    fn form_succeeded(&self, req: &AdminRequest, effects: Value) -> AdminResponse {
        if !req.is_inertia() {
            return AdminResponse::json(200, json!({ "effects": effects }));
        }
        let mut redirect_target: Option<String> = None;
        let mut flashed: Vec<Value> = Vec::new();
        for effect in effects.as_array().into_iter().flatten() {
            match effect.get("kind").and_then(Value::as_str) {
                Some("redirect") if redirect_target.is_none() => {
                    redirect_target = effect.get("href").and_then(Value::as_str).map(String::from);
                }
                _ => flashed.push(effect.clone()),
            }
        }
        let target = redirect_target
            .or_else(|| req.header("referer").map(String::from))
            .unwrap_or_else(|| self.config.prefix.clone());
        AdminResponse::see_other(target).with_flash(Flash {
            effects: flashed,
            errors: Map::new(),
        })
    }

    /// A form submission failed. Validation errors go back to the form (Inertia: redirect back
    /// with the errors flashed; JSON: `422`). Anything else is the error's own response.
    fn form_failed(&self, req: &AdminRequest, err: AdminError) -> AdminResponse {
        let AdminError::Validation(errors) = err else {
            return AdminResponse::from_error(err);
        };
        if !req.is_inertia() {
            return AdminResponse::from_error(AdminError::Validation(errors));
        }
        let back = req
            .header("referer")
            .map(String::from)
            .unwrap_or_else(|| self.config.prefix.clone());
        let errors: Map<String, Value> = errors
            .into_iter()
            .map(|(field, messages)| {
                (
                    field,
                    messages
                        .into_iter()
                        .next()
                        .map_or(Value::Null, Value::String),
                )
            })
            .collect();
        AdminResponse::see_other(back).with_flash(Flash {
            effects: Vec::new(),
            errors,
        })
    }
}

/// Upload field storage settings (PHP `UploadFieldConfig`).
struct UploadConfig {
    directory: String,
    private: bool,
}

fn upload_config(s: &S, field_name: &str) -> Option<UploadConfig> {
    let field = s
        .registry
        .fields
        .read()
        .expect("fields lock")
        .get(field_name)
        .cloned()
        .filter(|f| f.kind == "upload")?;
    let options = field.into_node().options;
    let directory = options
        .get("directory")
        .and_then(Value::as_str)
        .map(|d| d.trim_matches('/').to_string())
        .filter(|d| super::panel::ensure_relative_path(d).is_ok())
        .unwrap_or_else(|| "uploads".into());
    let private = options.get("visibility").and_then(Value::as_str) == Some("private");
    Some(UploadConfig { directory, private })
}

/// The `tbtop.export` params of a serialized action node, when it is an export action.
struct ExportParams {
    formats: Vec<String>,
    max_rows: usize,
    filename: Option<String>,
}

fn export_params(node: Value) -> Option<ExportParams> {
    let spec = node.pointer("/options/spec")?;
    if spec.get("handler").and_then(Value::as_str) != Some("tbtop.export") {
        return None;
    }
    let params = spec.get("params")?;
    Some(ExportParams {
        formats: params
            .get("formats")
            .and_then(Value::as_array)
            .map(|f| {
                f.iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_else(|| vec!["csv".into()]),
        max_rows: params
            .get("maxRows")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(50_000),
        filename: params
            .get("filename")
            .and_then(Value::as_str)
            .filter(|f| !f.is_empty())
            .map(String::from),
    })
}

/// A summary cell: the driver's aggregate, or `null` (logged) when it cannot compute one.
async fn summary_value(
    driver: &dyn QueryDriver,
    source: &str,
    query: &TableQuery,
    kind: &str,
    field: &str,
) -> Value {
    let Ok(func) = kind.parse::<Aggregate>() else {
        tracing::warn!(kind, field, "unknown summary aggregate");
        return Value::Null;
    };
    match driver.aggregate(source, query, func, field).await {
        Ok(v) => v,
        Err(err) => {
            tracing::warn!(%err, source, field, "summary aggregate failed");
            Value::Null
        }
    }
}

/// A display-safe file name: path separators and control characters replaced.
fn safe_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '"' | '<' | '>') {
                '_'
            } else {
                c
            }
        })
        .take(200)
        .collect();
    match cleaned.trim_matches('.') {
        "" => "file".to_string(),
        _ => cleaned,
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn is_endpoint_root(seg: &str) -> bool {
    matches!(
        seg,
        "form"
            | "forms"
            | "action"
            | "actions"
            | "modal"
            | "table"
            | "tables"
            | "cells"
            | "field"
            | "select-options"
            | "select-create"
            | "relation-search"
            | "relation-create"
            | "daterange-ranges"
            | "live-region"
            | "data"
            | "stat"
            | "chart"
            | "upload"
            | "uploads"
    )
}

fn build_table_query(
    table: &crate::dsl::TableBuilder,
    query: &HashMap<String, String>,
) -> TableQuery {
    let mut tq = TableQuery::new();
    tq.search_fields = table.searchable_fields.clone();
    tq.search_text = query.get("search").cloned();
    tq.page = query.get("page").and_then(|p| p.parse().ok()).unwrap_or(1);
    tq.per_page = query
        .get("perPage")
        .and_then(|p| p.parse().ok())
        .unwrap_or(table.default_per_page() as usize);

    if let Some(sort) = query.get("sort") {
        tq.sort_field = Some(sort.clone());
        tq.sort_dir = match query.get("dir").map(String::as_str) {
            Some(d) if d.eq_ignore_ascii_case("desc") => SortDir::Desc,
            _ => SortDir::Asc,
        };
    } else if let Some((field, dir)) = table.default_sort_spec() {
        tq.sort_field = Some(field);
        tq.sort_dir = if dir.eq_ignore_ascii_case("desc") {
            SortDir::Desc
        } else {
            SortDir::Asc
        };
    }

    let mut bracket_in: HashMap<String, Vec<Value>> = HashMap::new();
    for (k, v) in query {
        if let Some(col) = k.strip_prefix("col.").or_else(|| {
            k.strip_prefix("colSearch[")
                .and_then(|s| s.strip_suffix(']'))
        }) {
            if !v.trim().is_empty() {
                tq.clauses.push(Clause::Contains {
                    field: col.to_string(),
                    text: v.clone(),
                });
            }
        } else if let Some(rest) = k.strip_prefix("filters[") {
            if v.trim().is_empty() {
                continue;
            }
            if let Some((field, suffix)) = rest.split_once("][") {
                let sub = suffix.trim_end_matches(']');
                match sub {
                    "from" => tq.clauses.push(Clause::Gte {
                        field: field.to_string(),
                        value: Value::String(v.clone()),
                    }),
                    "to" => tq.clauses.push(Clause::Lte {
                        field: field.to_string(),
                        value: Value::String(v.clone()),
                    }),
                    _ => {
                        bracket_in
                            .entry(field.to_string())
                            .or_default()
                            .push(Value::String(v.trim().to_string()));
                    }
                }
            } else if let Some(field) = rest.strip_suffix(']') {
                let vals: Vec<Value> = v
                    .split(',')
                    .map(|s| Value::String(s.trim().to_string()))
                    .collect();
                bracket_in
                    .entry(field.to_string())
                    .or_default()
                    .extend(vals);
            }
        } else if let Some(filter) = k.strip_prefix("filter.")
            && !v.trim().is_empty()
        {
            let vals: Vec<Value> = v
                .split(',')
                .map(|s| Value::String(s.trim().to_string()))
                .collect();
            bracket_in
                .entry(filter.to_string())
                .or_default()
                .extend(vals);
        }
    }
    for (field, values) in bracket_in {
        tq.clauses.push(Clause::In { field, values });
    }

    tq
}

fn unwrap_payload(body: &Map<String, Value>) -> &Map<String, Value> {
    body.get("payload")
        .and_then(Value::as_object)
        .unwrap_or(body)
}

fn query_to_map(query: &HashMap<String, String>) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in query {
        m.insert(k.clone(), Value::String(v.clone()));
    }
    m
}

fn assert_no_server_actions_in_chrome(value: &Value, area: &str) {
    match value {
        Value::Array(items) => {
            for item in items {
                assert_no_server_actions_in_chrome(item, area);
            }
        }
        Value::Object(map) => {
            if map.get("kind").and_then(Value::as_str) == Some("action")
                && map
                    .get("options")
                    .and_then(|o| o.get("spec"))
                    .and_then(|sp| sp.get("type"))
                    .and_then(Value::as_str)
                    == Some("server")
            {
                let name = map.get("name").and_then(Value::as_str).unwrap_or("unnamed");
                panic!(
                    "Chrome trees are page-independent: server action \"{name}\" in chrome::{area}() cannot resolve outside a page. Use url() or custom() instead of handle()."
                );
            }
            for v in map.values() {
                assert_no_server_actions_in_chrome(v, area);
            }
        }
        _ => {}
    }
}
