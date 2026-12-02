use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Map, Value, json};

use crate::dsl::form::rule_entries_of;
use crate::dsl::{ActionCtx, AuthUser, FormSubmitCtx, RenderContext, S};
use crate::error::AdminError;
use crate::validation::{HostRule, HostRules, ValidationFailure, Validator};

use super::driver::{Clause, InMemoryDriver, QueryDriver, TableQuery, compute_aggregate};
use super::media::{InMemoryMediaLibrary, MediaLibrary, MediaListQuery};
use super::panel::{
    AbilityConfigurer, Disk, InMemoryDisk, InMemoryNotificationStore, NavItem, NotificationStore,
    Page, PanelConfig, UserResolver,
};
use super::xlsx::encode_xlsx;

/// Framework-agnostic HTTP request envelope handled by [`TabletopAdmin`].
#[derive(Debug, Clone)]
pub struct AdminRequest {
    pub method: String,
    pub path: String,
    pub query: HashMap<String, String>,
    pub headers: HashMap<String, String>,
    pub body: Option<Value>,
    pub raw_body: Option<Vec<u8>>,
    pub user: Option<AuthUser>,
}

impl AdminRequest {
    pub fn get(path: impl Into<String>) -> Self {
        Self {
            method: "GET".into(),
            path: path.into(),
            query: HashMap::new(),
            headers: HashMap::new(),
            body: None,
            raw_body: None,
            user: None,
        }
    }

    pub fn post(path: impl Into<String>, body: Value) -> Self {
        Self {
            method: "POST".into(),
            path: path.into(),
            query: HashMap::new(),
            headers: HashMap::new(),
            body: Some(body),
            raw_body: None,
            user: None,
        }
    }

    pub fn post_raw(
        path: impl Into<String>,
        content_type: impl Into<String>,
        bytes: Vec<u8>,
    ) -> Self {
        let mut headers = HashMap::new();
        headers.insert("content-type".into(), content_type.into());
        Self {
            method: "POST".into(),
            path: path.into(),
            query: HashMap::new(),
            headers,
            body: None,
            raw_body: Some(bytes),
            user: None,
        }
    }

    pub fn patch(path: impl Into<String>, body: Value) -> Self {
        Self {
            method: "PATCH".into(),
            path: path.into(),
            query: HashMap::new(),
            headers: HashMap::new(),
            body: Some(body),
            raw_body: None,
            user: None,
        }
    }

    pub fn delete(path: impl Into<String>) -> Self {
        Self {
            method: "DELETE".into(),
            path: path.into(),
            query: HashMap::new(),
            headers: HashMap::new(),
            body: None,
            raw_body: None,
            user: None,
        }
    }

    pub fn with_header(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.headers.insert(k.into().to_lowercase(), v.into());
        self
    }

    pub fn with_query(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.query.insert(k.into(), v.into());
        self
    }

    pub fn with_user(mut self, user: AuthUser) -> Self {
        self.user = Some(user);
        self
    }

    pub fn is_inertia(&self) -> bool {
        self.headers
            .get("x-inertia")
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    }
}

/// Framework-agnostic HTTP response emitted by [`TabletopAdmin`].
#[derive(Debug, Clone)]
pub struct AdminResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: AdminBody,
}

#[derive(Debug, Clone)]
pub enum AdminBody {
    Json(Value),
    Text(String),
    Bytes(Vec<u8>),
}

impl AdminResponse {
    pub fn json(status: u16, value: Value) -> Self {
        let mut headers = HashMap::new();
        headers.insert("content-type".into(), "application/json".into());
        Self {
            status,
            headers,
            body: AdminBody::Json(value),
        }
    }

    pub fn inertia(page_object: Value) -> Self {
        let mut headers = HashMap::new();
        headers.insert("content-type".into(), "application/json".into());
        headers.insert("x-inertia".into(), "true".into());
        headers.insert("vary".into(), "X-Inertia".into());
        Self {
            status: 200,
            headers,
            body: AdminBody::Json(page_object),
        }
    }

    pub fn html(html: String) -> Self {
        let mut headers = HashMap::new();
        headers.insert("content-type".into(), "text/html; charset=utf-8".into());
        Self {
            status: 200,
            headers,
            body: AdminBody::Text(html),
        }
    }

    pub fn csv(filename: &str, csv: String) -> Self {
        let mut headers = HashMap::new();
        headers.insert("content-type".into(), "text/csv; charset=utf-8".into());
        headers.insert(
            "content-disposition".into(),
            format!("attachment; filename=\"{filename}.csv\""),
        );
        Self {
            status: 200,
            headers,
            body: AdminBody::Text(csv),
        }
    }

    pub fn xlsx(filename: &str, bytes: Vec<u8>) -> Self {
        let mut headers = HashMap::new();
        headers.insert(
            "content-type".into(),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".into(),
        );
        headers.insert(
            "content-disposition".into(),
            format!("attachment; filename=\"{filename}.xlsx\""),
        );
        Self {
            status: 200,
            headers,
            body: AdminBody::Bytes(bytes),
        }
    }

    pub fn redirect(location: impl Into<String>) -> Self {
        let mut headers = HashMap::new();
        headers.insert("location".into(), location.into());
        Self {
            status: 302,
            headers,
            body: AdminBody::Text(String::new()),
        }
    }

    pub fn see_other(location: impl Into<String>) -> Self {
        let mut headers = HashMap::new();
        headers.insert("location".into(), location.into());
        Self {
            status: 303,
            headers,
            body: AdminBody::Text(String::new()),
        }
    }

    pub fn bytes(content_type: impl Into<String>, filename: Option<&str>, bytes: Vec<u8>) -> Self {
        let mut headers = HashMap::new();
        headers.insert("content-type".into(), content_type.into());
        if let Some(name) = filename {
            headers.insert(
                "content-disposition".into(),
                format!("attachment; filename=\"{name}\""),
            );
        }
        Self {
            status: 200,
            headers,
            body: AdminBody::Bytes(bytes),
        }
    }

    pub fn from_error(err: AdminError) -> Self {
        match err {
            AdminError::Validation(errors) => Self::json(
                422,
                json!({ "message": "The given data was invalid.", "errors": errors }),
            ),
            AdminError::NotFound(msg) => Self::json(404, json!({ "message": msg })),
            AdminError::Forbidden(msg) => Self::json(403, json!({ "message": msg })),
            AdminError::BadRequest(msg) => Self::json(400, json!({ "message": msg })),
            AdminError::Internal(e) => Self::json(500, json!({ "message": e.to_string() })),
        }
    }

    pub fn with_header(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.headers.insert(k.into().to_lowercase(), v.into());
        self
    }

    pub fn as_json(&self) -> Option<&Value> {
        match &self.body {
            AdminBody::Json(v) => Some(v),
            AdminBody::Text(_) | AdminBody::Bytes(_) => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match &self.body {
            AdminBody::Text(s) => Some(s),
            AdminBody::Json(_) | AdminBody::Bytes(_) => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match &self.body {
            AdminBody::Bytes(b) => Some(b),
            AdminBody::Json(_) | AdminBody::Text(_) => None,
        }
    }
}

/// Core Tabletop admin panel runtime, shared as a singleton in the Laravel for Rust container.
#[derive(Clone)]
pub struct TabletopAdmin {
    pub config: PanelConfig,
    pages: Vec<Arc<dyn Page>>,
    driver: Arc<dyn QueryDriver>,
    notifications: Arc<dyn NotificationStore>,
    disk: Arc<dyn Disk>,
    media: Arc<dyn MediaLibrary>,
    user_resolver: Option<UserResolver>,
    ability_configurer: Option<AbilityConfigurer>,
    logout_handler: Option<Arc<dyn Fn(&AdminRequest) + Send + Sync>>,
    host_rules: HostRules,
}

impl TabletopAdmin {
    pub fn new(config: PanelConfig) -> Self {
        Self {
            config,
            pages: Vec::new(),
            driver: Arc::new(InMemoryDriver::new()),
            notifications: Arc::new(InMemoryNotificationStore::new()),
            disk: Arc::new(InMemoryDisk::new()),
            media: Arc::new(InMemoryMediaLibrary::new()),
            user_resolver: None,
            ability_configurer: None,
            logout_handler: None,
            host_rules: HostRules::default(),
        }
    }

    /// Registers a validation [`HostRule`] answering to the Laravel rule `name`; a rule
    /// with neither a built-in check nor a registration fails validation with a `500`.
    pub fn host_rule(mut self, name: impl Into<String>, rule: impl HostRule + 'static) -> Self {
        self.host_rules.insert(name, rule);
        self
    }

    fn validator(&self) -> Validator<'_> {
        Validator::new()
            .driver(self.driver.as_ref())
            .host_rules(self.host_rules.clone())
    }

    /// Registers a host callback invoked on `POST {prefix}/logout` (e.g. to clear session/cookies).
    pub fn on_logout(mut self, f: impl Fn(&AdminRequest) + Send + Sync + 'static) -> Self {
        self.logout_handler = Some(Arc::new(f));
        self
    }

    pub fn page(mut self, page: impl Page + 'static) -> Self {
        self.pages.push(Arc::new(page));
        self
    }

    pub fn pages(mut self, pages: Vec<Arc<dyn Page>>) -> Self {
        self.pages.extend(pages);
        self
    }

    pub fn driver(mut self, driver: Arc<dyn QueryDriver>) -> Self {
        self.driver = driver;
        self
    }

    pub fn notifications(mut self, store: Arc<dyn NotificationStore>) -> Self {
        self.notifications = store;
        self
    }

    pub fn disk(mut self, disk: Arc<dyn Disk>) -> Self {
        self.disk = disk;
        self
    }

    pub fn media(mut self, media: Arc<dyn MediaLibrary>) -> Self {
        self.media = media;
        self
    }

    pub fn resolve_user(
        mut self,
        f: impl Fn(&HashMap<String, String>) -> Option<AuthUser> + Send + Sync + 'static,
    ) -> Self {
        self.user_resolver = Some(Arc::new(f));
        self
    }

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

    /// Dispatches an incoming HTTP request to the matching panel or page-scoped endpoint.
    pub async fn handle(&self, req: AdminRequest) -> AdminResponse {
        let user = req.user.clone().or_else(|| {
            self.user_resolver
                .as_ref()
                .and_then(|resolver| resolver(&req.headers))
        });

        let prefix = self.config.prefix.trim_end_matches('/');
        let rel = req
            .path
            .strip_prefix(prefix)
            .unwrap_or(&req.path)
            .trim_start_matches('/');

        // Panel-owned endpoints (`/_tbtop/...`, `/api/notifications`, `/locale`, `/logout`)
        if let Some(panel_sub) = rel.strip_prefix("_tbtop/") {
            return self.handle_panel_endpoint(panel_sub, &req, user).await;
        }
        if rel == "api/notifications" || rel.starts_with("api/notifications/") {
            let sub = rel.strip_prefix("api/").unwrap_or(rel);
            return self.handle_panel_endpoint(sub, &req, user).await;
        }
        if rel == "api/media" || rel.starts_with("api/media/") {
            let sub = rel
                .strip_prefix("api/media")
                .unwrap_or("")
                .trim_matches('/');
            return self.handle_media_endpoint(sub, &req).await;
        }
        if req.method.eq_ignore_ascii_case("POST") && (rel == "locale" || rel == "logout") {
            return self.handle_panel_endpoint(rel, &req, user).await;
        }

        // Match page + route params + optional sub-endpoint
        let (page, params, matched_slug, sub_segments) = match self.match_page(rel) {
            Some(found) => found,
            None => {
                if self.config.require_auth && user.is_none() {
                    if let Some(ref login) = self.config.login_url {
                        return AdminResponse::redirect(login.clone());
                    }
                    return AdminResponse::json(401, json!({ "message": "Unauthenticated." }));
                }
                return AdminResponse::json(404, json!({ "message": "Admin page not found." }));
            }
        };

        // Auth guard check (host owns login; public auth pages bypass require_auth)
        if self.config.require_auth && !page.is_public() && user.is_none() {
            if let Some(ref login) = self.config.login_url {
                return AdminResponse::redirect(login.clone());
            }
            return AdminResponse::json(401, json!({ "message": "Unauthenticated." }));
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

        if sub_segments.is_empty()
            && (req.method.eq_ignore_ascii_case("GET") || req.method.eq_ignore_ascii_case("HEAD"))
        {
            return self.render_page(
                page.as_ref(),
                &matched_slug,
                &s,
                structure.to_value(),
                &ctx,
                &req,
            );
        }

        self.handle_page_endpoint(&s, &sub_segments, &req, &ctx)
            .await
    }

    fn build_context(&self, user: Option<AuthUser>, req: &AdminRequest) -> RenderContext {
        let locale = req
            .query
            .get("locale")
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

    fn match_page(
        &self,
        rel: &str,
    ) -> Option<(Arc<dyn Page>, HashMap<String, String>, String, Vec<String>)> {
        let rel = rel.trim_matches('/');
        let rel_segs: Vec<&str> = if rel.is_empty() {
            Vec::new()
        } else {
            rel.split('/').collect()
        };

        // Best match scored by (matched_seg_count, static_seg_count), highest wins.
        let mut best: Option<(
            (usize, usize),
            Arc<dyn Page>,
            HashMap<String, String>,
            String,
            Vec<String>,
        )> = None;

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
                        Arc::clone(page),
                        HashMap::new(),
                        String::new(),
                        segs,
                    ));
                } else if best.is_none() && is_endpoint_root(rel_segs[0]) {
                    let segs = rel_segs.iter().map(|s| (*s).to_string()).collect();
                    best = Some((
                        (0, 0),
                        Arc::clone(page),
                        HashMap::new(),
                        String::new(),
                        segs,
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
                best = Some((score, Arc::clone(page), params, matched_slug, rest));
            }
        }

        best.map(|(_, page, params, slug, segs)| (page, params, slug, segs))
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

    fn render_page(
        &self,
        page: &dyn Page,
        matched_slug: &str,
        s: &S,
        structure: Value,
        ctx: &RenderContext,
        req: &AdminRequest,
    ) -> AdminResponse {
        let (flashed_effects, flashed_errors, had_flash) = read_flash_cookie(req);
        let nav = self.navigation(ctx);
        let nav_groups = self.navigation_groups(ctx);

        let mut form_data = Map::new();
        if let Ok(forms) = s.registry.forms.read() {
            for (name, form) in forms.iter() {
                form_data.insert(name.clone(), Value::Object(form.record.clone()));
            }
        }

        let env_wire = self
            .config
            .environment
            .as_ref()
            .map(|e| json!({ "label": e.label, "color": e.color }))
            .unwrap_or(Value::Null);

        let chrome_wire = self.serialize_chrome();

        let tbtop = json!({
            "panel": self.config.id,
            "user": ctx.user.as_ref().map(AuthUser::to_value),
            "nav": nav_groups,
            "userMenuItems": self.config.user_menu_items,
            "chrome": chrome_wire,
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

        let params_map: Map<String, Value> = ctx
            .params
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect();

        let page_object = json!({
            "component": self.config.inertia_component,
            "url": req.path,
            "version": self.config.inertia_version,
            "props": {
                "slug": matched_slug,
                "title": page.title(),
                "layout": page.layout(),
                "structure": structure,
                "data": form_data,
                "params": Value::Object(params_map),
                "tbtop": tbtop,
                "page": {
                    "title": page.title(),
                    "path": matched_slug,
                },
                "panel": self.config.to_prop_value(),
                "navigation": nav,
                "auth": {
                    "user": ctx.user.as_ref().map(AuthUser::to_value),
                },
                "locale": ctx.locale,
                "errors": flashed_errors,
                "flash": { "effects": flashed_effects },
            }
        });

        let clear_flash = |res: AdminResponse| {
            if had_flash {
                res.with_header("set-cookie", "tbtop_flash=; Path=/; Max-Age=0")
            } else {
                res
            }
        };

        if req.is_inertia() {
            return clear_flash(AdminResponse::inertia(page_object));
        }

        let json_payload = serde_json::to_string(&page_object)
            .unwrap_or_else(|_| "{}".into())
            .replace('<', "\\u003c");
        let title = page
            .title()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let brand = self
            .config
            .brand
            .name
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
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
        clear_flash(AdminResponse::html(html))
    }

    async fn handle_media_endpoint(&self, sub: &str, req: &AdminRequest) -> AdminResponse {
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
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(24),
                };
                let res = self.media.list(&query).await;
                AdminResponse::json(200, serde_json::to_value(res).unwrap_or(Value::Null))
            }
            ("POST", ["upload"]) => {
                let (name, mime, bytes, folder_id) = if let Some(mp) = parse_multipart_file(req) {
                    let fid = mp
                        .fields
                        .get("folderId")
                        .or_else(|| mp.fields.get("folder_id"))
                        .and_then(|s| s.parse::<i64>().ok());
                    (mp.filename, mp.content_type, mp.bytes, fid)
                } else {
                    let name = body_map
                        .get("name")
                        .or_else(|| body_map.get("filename"))
                        .and_then(Value::as_str)
                        .unwrap_or("file.bin")
                        .to_string();
                    let mime = body_map
                        .get("mime")
                        .and_then(Value::as_str)
                        .unwrap_or("application/octet-stream")
                        .to_string();
                    let bytes = body_map
                        .get("content")
                        .and_then(Value::as_str)
                        .map(|s| s.as_bytes().to_vec())
                        .unwrap_or_default();
                    let fid = body_map
                        .get("folderId")
                        .or_else(|| body_map.get("folder_id"))
                        .and_then(Value::as_i64);
                    (name, mime, bytes, fid)
                };
                let size = if !bytes.is_empty() {
                    bytes.len() as u64
                } else {
                    body_map.get("size").and_then(Value::as_u64).unwrap_or(0)
                };
                let url = body_map
                    .get("url")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .unwrap_or_else(|| format!("/storage/media/{name}"));
                let item = self
                    .media
                    .create_item(name, mime, size, url, folder_id)
                    .await;
                if !bytes.is_empty() {
                    self.media.store_bytes(item.id, bytes).await;
                }
                AdminResponse::json(201, serde_json::to_value(item).unwrap_or(Value::Null))
            }
            ("POST", ["import-url"]) => {
                let Some(url) = body_map
                    .get("url")
                    .and_then(Value::as_str)
                    .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
                else {
                    return AdminResponse::json(
                        422,
                        json!({ "message": "Invalid URL.", "errors": { "url": ["Must be a valid http(s) URL."] } }),
                    );
                };
                let name = body_map
                    .get("name")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .unwrap_or_else(|| {
                        url.split('/')
                            .next_back()
                            .filter(|s| !s.is_empty())
                            .unwrap_or("imported.bin")
                            .split('?')
                            .next()
                            .unwrap_or("imported.bin")
                            .to_string()
                    });
                let mime = body_map
                    .get("mime")
                    .and_then(Value::as_str)
                    .unwrap_or("application/octet-stream")
                    .to_string();
                let size = body_map.get("size").and_then(Value::as_u64).unwrap_or(0);
                let folder_id = body_map
                    .get("folderId")
                    .or_else(|| body_map.get("folder_id"))
                    .and_then(Value::as_i64);
                let item = self
                    .media
                    .create_item(name, mime, size, url.to_string(), folder_id)
                    .await;
                AdminResponse::json(201, serde_json::to_value(item).unwrap_or(Value::Null))
            }
            ("GET", [id_str, "download"]) => {
                let Ok(id) = id_str.parse::<i64>() else {
                    return AdminResponse::json(404, json!({ "message": "Media not found." }));
                };
                let Some(item) = self.media.get(id).await else {
                    return AdminResponse::json(404, json!({ "message": "Media not found." }));
                };
                let bytes = self.media.get_bytes(id).await.unwrap_or_default();
                AdminResponse::bytes(item.mime, Some(&item.name), bytes)
            }
            ("POST", [id_str, "replace"]) => {
                let Ok(id) = id_str.parse::<i64>() else {
                    return AdminResponse::json(404, json!({ "message": "Media not found." }));
                };
                let (name, mime, bytes) = if let Some(mp) = parse_multipart_file(req) {
                    (mp.filename, mp.content_type, mp.bytes)
                } else {
                    let name = body_map
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("file.bin")
                        .to_string();
                    let mime = body_map
                        .get("mime")
                        .and_then(Value::as_str)
                        .unwrap_or("application/octet-stream")
                        .to_string();
                    let bytes = body_map
                        .get("content")
                        .and_then(Value::as_str)
                        .map(|s| s.as_bytes().to_vec())
                        .unwrap_or_default();
                    (name, mime, bytes)
                };
                match self.media.replace_item(id, name, mime, bytes).await {
                    Some(item) => {
                        AdminResponse::json(200, serde_json::to_value(item).unwrap_or(Value::Null))
                    }
                    None => AdminResponse::json(404, json!({ "message": "Media not found." })),
                }
            }
            ("GET", ["folders"]) => {
                let parent = req.query.get("parent").and_then(|s| s.parse::<i64>().ok());
                let folders = self.media.list_folders(parent).await;
                AdminResponse::json(200, json!({ "data": folders }))
            }
            ("POST", ["folders"]) => {
                let name = body_map
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Untitled")
                    .to_string();
                let parent_id = body_map
                    .get("parentId")
                    .or_else(|| body_map.get("parent_id"))
                    .and_then(Value::as_i64);
                let folder = self.media.create_folder(name, parent_id).await;
                AdminResponse::json(201, serde_json::to_value(folder).unwrap_or(Value::Null))
            }
            ("PATCH", ["folders", id_str]) => {
                let Ok(id) = id_str.parse::<i64>() else {
                    return AdminResponse::json(400, json!({ "message": "Invalid folder id." }));
                };
                let name = body_map
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Untitled")
                    .to_string();
                match self.media.update_folder(id, name).await {
                    Some(f) => {
                        AdminResponse::json(200, serde_json::to_value(f).unwrap_or(Value::Null))
                    }
                    None => AdminResponse::json(404, json!({ "message": "Folder not found." })),
                }
            }
            ("DELETE", ["folders", id_str]) => {
                let Ok(id) = id_str.parse::<i64>() else {
                    return AdminResponse::json(400, json!({ "message": "Invalid folder id." }));
                };
                if self.media.delete_folder(id).await {
                    AdminResponse::json(200, json!({ "ok": true }))
                } else {
                    AdminResponse::json(404, json!({ "message": "Folder not found." }))
                }
            }
            ("GET", [id_str]) => {
                let Ok(id) = id_str.parse::<i64>() else {
                    return AdminResponse::json(404, json!({ "message": "Media not found." }));
                };
                match self.media.get(id).await {
                    Some(item) => {
                        AdminResponse::json(200, serde_json::to_value(item).unwrap_or(Value::Null))
                    }
                    None => AdminResponse::json(404, json!({ "message": "Media not found." })),
                }
            }
            ("PATCH", [id_str]) => {
                let Ok(id) = id_str.parse::<i64>() else {
                    return AdminResponse::json(404, json!({ "message": "Media not found." }));
                };
                match self.media.update_item(id, &body_map).await {
                    Some(item) => {
                        AdminResponse::json(200, serde_json::to_value(item).unwrap_or(Value::Null))
                    }
                    None => AdminResponse::json(404, json!({ "message": "Media not found." })),
                }
            }
            ("DELETE", [id_str]) => {
                let Ok(id) = id_str.parse::<i64>() else {
                    return AdminResponse::json(404, json!({ "message": "Media not found." }));
                };
                if self.media.delete_item(id).await {
                    AdminResponse::json(200, json!({ "ok": true }))
                } else {
                    AdminResponse::json(404, json!({ "message": "Media not found." }))
                }
            }
            _ => AdminResponse::json(404, json!({ "message": "Media endpoint not found." })),
        }
    }

    async fn handle_panel_endpoint(
        &self,
        sub: &str,
        req: &AdminRequest,
        user: Option<AuthUser>,
    ) -> AdminResponse {
        let segs: Vec<&str> = sub.split('/').filter(|s| !s.is_empty()).collect();
        match (req.method.as_str(), segs.as_slice()) {
            ("GET", ["notifications"]) => {
                let items = self.notifications.list(user.as_ref()).await;
                let unread = items.iter().filter(|n| !n.read).count();
                AdminResponse::json(
                    200,
                    json!({
                        "data": items,
                        "notifications": items,
                        "unread": unread,
                        "unreadCount": unread,
                    }),
                )
            }
            ("POST", ["notifications", "read"]) | ("POST", ["notifications", "read-all"]) => {
                let id = req
                    .body
                    .as_ref()
                    .and_then(|b| b.get("id"))
                    .and_then(Value::as_str);
                self.notifications.mark_read(user.as_ref(), id).await;
                AdminResponse::json(200, json!({ "ok": true }))
            }
            ("POST", ["notifications", id, "read"]) => {
                self.notifications.mark_read(user.as_ref(), Some(*id)).await;
                AdminResponse::json(200, json!({ "ok": true }))
            }
            ("DELETE", ["notifications"]) => {
                self.notifications.clear(user.as_ref()).await;
                AdminResponse::json(200, json!({ "ok": true }))
            }
            ("DELETE", ["notifications", id]) => {
                self.notifications.delete(user.as_ref(), id).await;
                AdminResponse::json(200, json!({ "ok": true }))
            }
            ("POST", ["logout"]) => {
                if let Some(ref handler) = self.logout_handler {
                    handler(req);
                }
                let target = self
                    .config
                    .login_url
                    .clone()
                    .unwrap_or_else(|| self.config.prefix.clone());
                AdminResponse::redirect(target)
            }
            ("POST", ["locale"]) => {
                let locale = req
                    .body
                    .as_ref()
                    .and_then(|b| b.get("locale"))
                    .and_then(Value::as_str)
                    .unwrap_or(&self.config.default_locale);
                if !self.config.locales.iter().any(|l| l == locale) {
                    return AdminResponse::json(
                        422,
                        json!({ "errors": { "locale": ["Unsupported locale."] } }),
                    );
                }
                AdminResponse::json(200, json!({ "locale": locale }))
            }
            _ => AdminResponse::json(404, json!({ "message": "Panel endpoint not found." })),
        }
    }

    async fn handle_page_endpoint(
        &self,
        s: &S,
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
                    Err(ValidationFailure::Internal(err)) => {
                        return AdminResponse::from_error(AdminError::internal(err));
                    }
                    Err(ValidationFailure::Invalid(errors)) => {
                        if req.is_inertia()
                            && let Some(referer) = req
                                .headers
                                .iter()
                                .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
                                .map(|(_, v)| v.clone())
                        {
                            let cookie = encode_flash_cookie(
                                &Value::Array(Vec::new()),
                                &serde_json::to_value(&errors).unwrap_or(json!({})),
                            );
                            return AdminResponse::see_other(referer)
                                .with_header("set-cookie", cookie);
                        }
                        return AdminResponse::json(
                            422,
                            json!({ "message": "The given data was invalid.", "errors": errors }),
                        );
                    }
                };
                let Some(handler) = form.submit_handler else {
                    return AdminResponse::json(200, json!({ "effects": [] }));
                };
                let submit_ctx = FormSubmitCtx {
                    data: validated,
                    user: ctx.user.clone(),
                };
                match handler(submit_ctx).await {
                    Ok(effects) => {
                        let effects_val = effects.to_value();
                        if req.is_inertia() {
                            let mut redirect_target: Option<String> = None;
                            let mut non_redirect: Vec<Value> = Vec::new();
                            if let Some(arr) = effects_val.as_array() {
                                for e in arr {
                                    if e.get("kind").and_then(Value::as_str) == Some("redirect") {
                                        if let Some(href) = e.get("href").and_then(Value::as_str) {
                                            redirect_target = Some(href.to_string());
                                        }
                                    } else {
                                        non_redirect.push(e.clone());
                                    }
                                }
                            }
                            let target = redirect_target
                                .or_else(|| {
                                    req.headers
                                        .iter()
                                        .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
                                        .map(|(_, v)| v.clone())
                                })
                                .unwrap_or_else(|| self.config.prefix.clone());
                            let mut res = AdminResponse::see_other(target);
                            if !non_redirect.is_empty() {
                                let cookie =
                                    encode_flash_cookie(&Value::Array(non_redirect), &json!({}));
                                res = res.with_header("set-cookie", cookie);
                            }
                            return res;
                        }
                        AdminResponse::json(200, json!({ "effects": effects_val }))
                    }
                    Err(err) => AdminResponse::from_error(err),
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
                        400,
                        json!({ "message": "Table is not reorderable." }),
                    );
                };
                let ids = body_map
                    .get("ids")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let source = table.table_source.as_deref().unwrap_or(&table.name);
                match self.driver.reorder(source, &col, &ids).await {
                    Ok(()) => AdminResponse::json(200, json!({ "ok": true })),
                    Err(err) => AdminResponse::json(500, json!({ "message": err })),
                }
            }

            // GET .../table/<name>/export or GET .../tables/<name>/export/<action>
            ("GET", ["table", table_name, "export"])
            | ("GET", ["tables", table_name, "export", _]) => {
                self.handle_table_export(s, table_name, req).await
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
                AdminResponse::json(200, json!({ "option": option }))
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

            // POST .../uploads/<field> or POST .../upload/<field> (multipart or JSON)
            ("POST", ["upload", field_name]) | ("POST", ["uploads", field_name]) => {
                let (filename, bytes) = if let Some(mp) = parse_multipart_file(req) {
                    (mp.filename, mp.bytes)
                } else {
                    let filename = body_map
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("upload.bin")
                        .to_string();
                    let content = body_map
                        .get("content")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    (filename, content.as_bytes().to_vec())
                };
                match self.disk.put(field_name, &filename, bytes).await {
                    Ok(stored) => AdminResponse::json(200, json!(stored)),
                    Err(err) => AdminResponse::json(500, json!({ "message": err })),
                }
            }

            // GET .../uploads/<field>/view?path=... (signed private upload viewer)
            ("GET", ["uploads", _field_name, "view"])
            | ("GET", ["upload", _field_name, "view"]) => {
                let Some(path) = req.query.get("path") else {
                    return AdminResponse::json(
                        400,
                        json!({ "message": "Missing path parameter." }),
                    );
                };
                match self.disk.get(path).await {
                    Some(bytes) => {
                        let ct = guess_mime(path);
                        AdminResponse::bytes(ct, None, bytes)
                    }
                    None => AdminResponse::json(404, json!({ "message": "File not found." })),
                }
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

        let res = match self.driver.query(source, &tq).await {
            Ok(r) => r,
            Err(err) => return AdminResponse::json(500, json!({ "message": err })),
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
                    self.driver
                        .aggregate(source, &tq, &sum.kind, &col.name)
                        .await
                        .unwrap_or_else(|_| compute_aggregate(&rows, &sum.kind, &col.name))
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
                let cnt = self.driver.count(source, &tab_q).await.unwrap_or(0);
                tab_counts.insert(tab.name.clone(), Value::Number((cnt as u64).into()));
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
        if let Err(err) = self.driver.update_row(source, id, &patch).await {
            return AdminResponse::json(500, json!({ "message": err }));
        }

        let effects = if let Some(ref on_save) = col.on_save_fn {
            match on_save(id.clone(), value).await {
                Ok(Some(e)) => e.to_value(),
                Ok(None) => Value::Array(Vec::new()),
                Err(err) => return AdminResponse::json(500, json!({ "message": err })),
            }
        } else {
            Value::Array(Vec::new())
        };

        AdminResponse::json(200, json!({ "ok": true, "effects": effects }))
    }

    async fn handle_table_export(
        &self,
        s: &S,
        table_name: &str,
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

        let source = table.table_source.as_deref().unwrap_or(&table.name);
        let mut tq = build_table_query(&table, &req.query);
        tq.page = 1;
        tq.per_page = 50_000;

        let res = match self.driver.query(source, &tq).await {
            Ok(r) => r,
            Err(err) => return AdminResponse::json(500, json!({ "message": err })),
        };

        let export_cols: Vec<(&str, String)> = table
            .columns
            .iter()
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

        let format = req
            .query
            .get("format")
            .map(|s| s.to_lowercase())
            .unwrap_or_else(|| "csv".into());
        if format == "xlsx" {
            let headers: Vec<String> = export_cols.iter().map(|(_, h)| h.clone()).collect();
            let rows: Vec<Vec<Value>> = res
                .rows
                .iter()
                .map(|row| {
                    export_cols
                        .iter()
                        .map(|(k, _)| row.get(*k).cloned().unwrap_or(Value::Null))
                        .collect()
                })
                .collect();
            let bytes = encode_xlsx(&headers, &rows);
            return AdminResponse::xlsx(&table.name, bytes);
        }

        let mut csv = String::new();
        let headers: Vec<String> = export_cols.iter().map(|(_, h)| csv_escape(h)).collect();
        csv.push_str(&headers.join(","));
        csv.push('\n');

        for row in &res.rows {
            let line: Vec<String> = export_cols
                .iter()
                .map(|(col, _)| {
                    let s = match row.get(*col) {
                        None | Some(Value::Null) => String::new(),
                        Some(Value::String(s)) => s.clone(),
                        Some(other) => other.to_string(),
                    };
                    csv_escape(&s)
                })
                .collect();
            csv.push_str(&line.join(","));
            csv.push('\n');
        }

        let filename = req
            .query
            .get("filename")
            .map(String::as_str)
            .unwrap_or(table_name);
        AdminResponse::csv(filename, csv)
    }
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
        tq.sort_dir = query.get("dir").cloned().unwrap_or_else(|| "asc".into());
    } else if let Some((field, dir)) = table.default_sort_spec() {
        tq.sort_field = Some(field);
        tq.sort_dir = dir;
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

struct MultipartFile {
    filename: String,
    content_type: String,
    bytes: Vec<u8>,
    fields: HashMap<String, String>,
}

fn parse_multipart_file(req: &AdminRequest) -> Option<MultipartFile> {
    let ct = req.headers.get("content-type")?;
    if !ct.to_lowercase().contains("multipart/form-data") {
        return None;
    }
    let boundary = ct
        .split(';')
        .find_map(|p| p.trim().strip_prefix("boundary="))?
        .trim_matches('"');
    let raw = req.raw_body.as_deref()?;
    let delim = format!("--{boundary}").into_bytes();

    let mut filename: Option<String> = None;
    let mut file_ct = "application/octet-stream".to_string();
    let mut file_bytes: Vec<u8> = Vec::new();
    let mut fields: HashMap<String, String> = HashMap::new();

    let mut pos = 0;
    while let Some(rel_start) = find_subslice(&raw[pos..], &delim) {
        let part_start = pos + rel_start + delim.len();
        if part_start + 2 <= raw.len() && &raw[part_start..part_start + 2] == b"--" {
            break;
        }
        let part_start = if raw.get(part_start..part_start + 2) == Some(b"\r\n") {
            part_start + 2
        } else {
            part_start
        };
        let next_delim = match find_subslice(&raw[part_start..], &delim) {
            Some(off) => part_start + off,
            None => raw.len(),
        };
        let mut part = &raw[part_start..next_delim];
        if part.ends_with(b"\r\n") {
            part = &part[..part.len() - 2];
        }
        if let Some(hdr_end) = find_subslice(part, b"\r\n\r\n") {
            let hdr_str = String::from_utf8_lossy(&part[..hdr_end]);
            let body = &part[hdr_end + 4..];
            let mut part_name = None;
            let mut part_filename = None;
            let mut part_ct = None;
            for line in hdr_str.lines() {
                let lower = line.to_lowercase();
                if lower.starts_with("content-disposition:") {
                    for seg in line.split(';') {
                        let seg = seg.trim();
                        if let Some(v) = seg.strip_prefix("name=") {
                            part_name = Some(v.trim_matches('"').to_string());
                        } else if let Some(v) = seg.strip_prefix("filename=") {
                            part_filename = Some(v.trim_matches('"').to_string());
                        }
                    }
                } else if lower.starts_with("content-type:") {
                    part_ct = Some(line["content-type:".len()..].trim().to_string());
                }
            }
            if let Some(fname) = part_filename {
                filename = Some(fname);
                if let Some(ct_val) = part_ct {
                    file_ct = ct_val;
                }
                file_bytes = body.to_vec();
            } else if let Some(name) = part_name {
                fields.insert(name, String::from_utf8_lossy(body).to_string());
            }
        }
        pos = next_delim;
    }

    Some(MultipartFile {
        filename: filename?,
        content_type: file_ct,
        bytes: file_bytes,
        fields,
    })
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn guess_mime(path: &str) -> &'static str {
    match path.rsplit('.').next().map(|s| s.to_lowercase()).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("pdf") => "application/pdf",
        Some("txt") => "text/plain; charset=utf-8",
        Some("json") => "application/json",
        Some("csv") => "text/csv; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn encode_flash_cookie(effects: &Value, errors: &Value) -> String {
    let payload = json!({ "effects": effects, "errors": errors });
    let raw = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".into());
    let encoded: String = url::form_urlencoded::byte_serialize(raw.as_bytes()).collect();
    format!("tbtop_flash={encoded}; Path=/; HttpOnly; SameSite=Lax")
}

fn read_flash_cookie(req: &AdminRequest) -> (Value, Value, bool) {
    let Some(cookie_hdr) = req.headers.get("cookie") else {
        return (Value::Array(Vec::new()), json!({}), false);
    };
    for pair in cookie_hdr.split(';') {
        if let Some(val) = pair.trim().strip_prefix("tbtop_flash=")
            && !val.is_empty()
        {
            let decoded: String = url::form_urlencoded::parse(format!("v={val}").as_bytes())
                .next()
                .map(|(_, v)| v.into_owned())
                .unwrap_or_default();
            if let Ok(parsed) = serde_json::from_str::<Value>(&decoded) {
                let effects = parsed
                    .get("effects")
                    .cloned()
                    .unwrap_or_else(|| Value::Array(Vec::new()));
                let errors = parsed.get("errors").cloned().unwrap_or_else(|| json!({}));
                return (effects, errors, true);
            }
        }
    }
    (Value::Array(Vec::new()), json!({}), false)
}

fn query_to_map(query: &HashMap<String, String>) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in query {
        m.insert(k.clone(), Value::String(v.clone()));
    }
    m
}

fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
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
