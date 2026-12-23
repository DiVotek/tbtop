//! The request side of a panel route: the middleware that binds the panel and page to a
//! route, and the extractors handlers take ([`PanelRequest`], [`PanelUser`],
//! [`ResolvedPage`]). PHP: `SetCurrentPanel`, `Http/ResolvedPage`, `Http/AuthorizesPage`.

use std::collections::HashMap;
use std::sync::Arc;

use futures::future::BoxFuture;
use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::Method;
use laravel::axum::http::request::Parts;
use laravel::http::{
    IntoResponse, Json, Middleware, Next, Redirect, Request, Response, StatusCode,
};
use laravel::inertia::Inertia;
use laravel::routing::Params;
use laravel::session::Session;
use serde_json::json;

use crate::auth::RequestAuth;
use crate::dsl::{AuthUser, Node, PageRegistry, RenderContext, S};
use crate::error::AdminError;

use super::admin::{INTENDED_SESSION_KEY, LOCALE_SESSION_KEY, TabletopAdmin};
use super::panel::Page;
use super::signing::UrlSigner;

/// Reads the host guard of one request (see `TabletopServiceProvider::auth`).
pub(crate) type GuardResolver = Arc<
    dyn for<'a> Fn(&'a Parts) -> BoxFuture<'a, laravel::Result<Arc<dyn RequestAuth>>> + Send + Sync,
>;

/// Group middleware of every panel route: resolves the host guard, reads the session locale
/// and the URL signer, and runs the rest of the request with the guard as
/// [`current_auth`](crate::auth::current_auth).
#[derive(Clone)]
pub(crate) struct SetCurrentPanel {
    admin: Arc<TabletopAdmin>,
    guard: Option<GuardResolver>,
}

impl SetCurrentPanel {
    pub(crate) fn new(admin: Arc<TabletopAdmin>, guard: Option<GuardResolver>) -> Self {
        Self { admin, guard }
    }
}

/// What [`SetCurrentPanel`] binds to the request.
#[derive(Clone)]
pub(crate) struct CurrentPanel {
    admin: Arc<TabletopAdmin>,
    auth: Option<Arc<dyn RequestAuth>>,
    signer: Option<UrlSigner>,
    session_locale: Option<String>,
}

impl Middleware for SetCurrentPanel {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let client_ip = request.ip();
        let (parts, body) = request.into_http().into_parts();
        let auth = match &self.guard {
            Some(resolve) => Some(resolve(&parts).await?),
            None => None,
        };
        let mut request = Request::from_http(laravel::axum::http::Request::from_parts(parts, body));

        let session_locale = match request.session() {
            Ok(session) => session.get::<String>(LOCALE_SESSION_KEY),
            Err(err) => {
                tracing::warn!(error = %err, "tbtop-admin: panel request without a session (panel routes belong in the `web` group)");
                None
            }
        };
        let signer = match request.encrypter() {
            Ok(encrypter) => UrlSigner::new(encrypter.keys().map(<[u8]>::to_vec)),
            Err(err) => {
                tracing::warn!(error = %err, "tbtop-admin: no APP_KEY, private upload URLs are disabled");
                None
            }
        };
        request.extensions_mut().insert(CurrentPanel {
            admin: Arc::clone(&self.admin),
            auth: auth.clone(),
            signer,
            session_locale,
        });
        let gate = self.admin.gate.clone();
        let session = request.session().ok().cloned();
        Ok(crate::auth::with_auth(auth, gate, client_ip, session, next.run(request)).await)
    }
}

/// Middleware of the routes added with [`TabletopAdmin::routes`]: the panel's guest check
/// ([`PanelRequest::deny_guest`]) before the handler runs.
#[derive(Clone)]
pub(crate) struct RequirePanelUser;

impl Middleware for RequirePanelUser {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let (mut parts, body) = request.into_http().into_parts();
        if let Err(Rejection(response)) = PanelUser::from_request_parts(&mut parts, &()).await {
            return Ok(response);
        }
        let request = Request::from_http(laravel::axum::http::Request::from_parts(parts, body));
        Ok(next.run(request).await)
    }
}

/// Route middleware binding a page to its routes (the page itself and its endpoints). The
/// flag marks the page's own `GET` route, a visit that answers errors as pages.
#[derive(Clone)]
pub(crate) struct BindPage(pub(crate) Arc<dyn Page>, pub(crate) bool);

/// On the request of a page's own `GET` route (see [`BindPage`]).
#[derive(Clone)]
struct PageVisit;

#[derive(Clone)]
struct CurrentPage(Arc<dyn Page>);

impl Middleware for BindPage {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        request
            .extensions_mut()
            .insert(CurrentPage(Arc::clone(&self.0)));
        if self.1 {
            request.extensions_mut().insert(PageVisit);
        }
        Ok(next.run(request).await)
    }
}

/// An extractor's early answer (a guest redirect, a `403`, a `404`).
pub(crate) struct Rejection(Response);

impl From<AdminError> for Rejection {
    fn from(err: AdminError) -> Self {
        Self(err.into_response())
    }
}

impl laravel::axum::response::IntoResponse for Rejection {
    fn into_response(self) -> laravel::axum::response::Response {
        self.0.into_http()
    }
}

/// The request headers the panel's responses depend on.
#[derive(Debug, Clone)]
pub(crate) struct RequestMeta {
    pub path: String,
    pub inertia: bool,
    pub wants_json: bool,
    pub referer: Option<String>,
    /// `?locale=` on the request.
    pub locale: Option<String>,
}

impl RequestMeta {
    fn of(parts: &Parts) -> Self {
        let header = |name: &str| parts.headers.get(name).and_then(|v| v.to_str().ok());
        let inertia = header("x-inertia").is_some_and(|v| v.eq_ignore_ascii_case("true"));
        let accepts_json =
            header("accept").is_some_and(|a| a.contains("/json") || a.contains("+json"));
        let ajax =
            header("x-requested-with").is_some_and(|v| v.eq_ignore_ascii_case("XMLHttpRequest"));
        let locale = parts.uri.query().and_then(|q| {
            url::form_urlencoded::parse(q.as_bytes())
                .find(|(k, _)| k == "locale")
                .map(|(_, v)| v.into_owned())
        });
        Self {
            path: parts.uri.path().to_string(),
            inertia,
            wants_json: !inertia && (accepts_json || ajax),
            referer: header("referer").map(String::from),
            locale,
        }
    }
}

/// A request on a panel route, guest or not: the panel, the signed-in user and the render
/// context. Handlers that serve guests too (locale, logout) take this; the rest take
/// [`PanelUser`] or [`ResolvedPage`].
pub(crate) struct PanelRequest {
    pub admin: Arc<TabletopAdmin>,
    pub auth: Option<Arc<dyn RequestAuth>>,
    pub signer: Option<UrlSigner>,
    pub meta: RequestMeta,
    pub ctx: RenderContext,
    /// The session and the page a guest turned away to the login page asked for (`GET`
    /// requests with a session only), for [`deny_guest`](Self::deny_guest) to remember.
    intended: Option<(Session, String)>,
}

impl PanelRequest {
    pub fn user(&self) -> Option<&AuthUser> {
        self.ctx.user.as_ref()
    }

    /// Where "back" is: the referring page, else the panel root.
    pub fn back(&self) -> String {
        self.meta
            .referer
            .clone()
            .unwrap_or_else(|| self.admin.config.prefix.clone())
    }

    /// The guest answer when the panel requires auth: `401` for JSON clients, else a redirect
    /// to the login page.
    pub fn deny_guest(&self) -> Result<(), Rejection> {
        let config = &self.admin.config;
        if !config.require_auth || self.ctx.user.is_some() {
            return Ok(());
        }
        let unauthenticated = || {
            Json(json!({ "message": "Unauthenticated." }))
                .into_response()
                .with_status(StatusCode::UNAUTHORIZED)
        };
        Err(Rejection(match (&config.login_url, self.meta.wants_json) {
            (Some(login), false) => {
                // As laravel's Authenticate: the sign-in sends the guest back here.
                if let Some((session, url)) = &self.intended {
                    session.put(INTENDED_SESSION_KEY, url);
                }
                Redirect::to(login.clone()).into_response()
            }
            _ => unauthenticated(),
        }))
    }

    /// [`deny_guest`](Self::deny_guest), then the panel's [gate](crate::TabletopAdmin::gate):
    /// a signed-in user it refuses gets a `403`.
    pub async fn authorize(&self) -> Result<(), Rejection> {
        self.deny_guest()?;
        let (Some(gate), Some(user)) = (&self.admin.gate, &self.ctx.user) else {
            return Ok(());
        };
        match gate.allows(user).await? {
            true => Ok(()),
            false => Err(AdminError::forbidden("Forbidden.").into()),
        }
    }
}

impl PanelRequest {
    /// The request of an agent acting as `user` (an MCP call): JSON answers, no session,
    /// the panel's default locale.
    pub(crate) fn for_agent(
        admin: Arc<TabletopAdmin>,
        user: AuthUser,
        signer: Option<UrlSigner>,
        path: String,
    ) -> Self {
        let ctx = admin.render_context(Some(user), None);
        Self {
            admin,
            auth: None,
            signer,
            meta: RequestMeta {
                path,
                inertia: false,
                wants_json: true,
                referer: None,
                locale: None,
            },
            ctx,
            intended: None,
        }
    }
}

impl<St: Send + Sync> FromRequestParts<St> for PanelRequest {
    type Rejection = Rejection;

    async fn from_request_parts(parts: &mut Parts, _state: &St) -> Result<Self, Rejection> {
        let panel = parts
            .extensions
            .get::<CurrentPanel>()
            .cloned()
            .ok_or_else(|| {
                AdminError::internal_message("panel route without SetCurrentPanel middleware")
            })?;
        let user = match &panel.auth {
            Some(auth) => auth.user().await?,
            None => None,
        };
        let meta = RequestMeta::of(parts);
        let locale = meta.locale.as_deref().or(panel.session_locale.as_deref());
        let ctx = panel.admin.render_context(user, locale);
        // The rest of the request runs in the panel's UI locale: `lang::get!`, validation
        // messages and the mails it sends follow the panel's language.
        super::translate::set_locale(&ctx.locale);
        // Only the path and query: an absolute-form request URI must not send the sign-in
        // off-site. deny_guest stores it for a page visit only, not a JSON fetch.
        let intended = match (
            parts.method == Method::GET,
            parts.extensions.get::<Session>(),
            parts.uri.path_and_query(),
        ) {
            (true, Some(session), Some(target)) => Some((session.clone(), target.to_string())),
            _ => None,
        };
        Ok(Self {
            admin: panel.admin,
            auth: panel.auth,
            signer: panel.signer,
            meta,
            ctx,
            intended,
        })
    }
}

/// A [`PanelRequest`] that passed the panel's guest check.
pub(crate) struct PanelUser(pub PanelRequest);

impl<St: Send + Sync> FromRequestParts<St> for PanelUser {
    type Rejection = Rejection;

    async fn from_request_parts(parts: &mut Parts, state: &St) -> Result<Self, Rejection> {
        let req = PanelRequest::from_request_parts(parts, state).await?;
        req.authorize().await?;
        Ok(Self(req))
    }
}

/// The page a page-scoped route belongs to, authorized and built: its structure and the
/// registry of its forms, actions, tables and fields.
pub(crate) struct ResolvedPage {
    pub req: PanelRequest,
    pub page: Arc<dyn Page>,
    /// The page's path with its parameters filled in (`posts/5/edit`).
    pub slug: String,
    pub structure: Node,
    pub registry: PageRegistry,
}

impl ResolvedPage {
    pub fn ctx(&self) -> &RenderContext {
        &self.req.ctx
    }

    pub fn admin(&self) -> &TabletopAdmin {
        &self.req.admin
    }
}

impl<St: Send + Sync> FromRequestParts<St> for ResolvedPage {
    type Rejection = Rejection;

    async fn from_request_parts(parts: &mut Parts, state: &St) -> Result<Self, Rejection> {
        let mut req = PanelRequest::from_request_parts(parts, state).await?;
        let page = parts
            .extensions
            .get::<CurrentPage>()
            .map(|p| Arc::clone(&p.0))
            .ok_or_else(|| {
                AdminError::internal_message("page route without BindPage middleware")
            })?;
        if !page.is_public() {
            req.authorize().await?;
        }
        // laravel-rust 0.2 keeps the matched route on the request context rather than in the
        // extensions; `Params` reads either.
        let route_params: Vec<(String, String)> =
            Params::<HashMap<String, String>>::from_request_parts(parts, state)
                .await
                .map(|Params(map)| map.into_iter().collect())
                .unwrap_or_default();
        let structure = match Self::structure(&mut req, &page, &route_params).await {
            Ok(built) => built,
            // A missing record (`find_or_fail`, `first_or_fail`, `AdminError::not_found`) or a
            // refusal (`can_view`, `AdminError::forbidden`) on a visit is the panel's error page,
            // as `ModelNotFoundException` and `abort(403)` are in PHP: Inertia rejects a bare
            // JSON answer.
            Err(err)
                if matches!(err.status_code(), 403 | 404)
                    && !req.meta.wants_json
                    && parts.extensions.get::<PageVisit>().is_some() =>
            {
                let Ok(inertia) = Inertia::from_request_parts(parts, state).await else {
                    return Err(err.into());
                };
                let status =
                    StatusCode::from_u16(err.status_code()).unwrap_or(StatusCode::NOT_FOUND);
                return Err(Rejection(
                    super::pages::error_page(&req, &inertia, status)
                        .await
                        .unwrap_or_else(IntoResponse::into_response),
                ));
            }
            Err(err) => return Err(err.into()),
        };
        Ok(Self::index(req, page, structure)?)
    }
}

impl ResolvedPage {
    /// `page` built for `req` with its route parameters, outside the router (an MCP tool
    /// call): the caller has run the panel's gate; the page's own `can_view` runs here.
    pub(crate) async fn resolve(
        mut req: PanelRequest,
        page: Arc<dyn Page>,
        route_params: &[(String, String)],
    ) -> Result<Self, AdminError> {
        let structure = Self::structure(&mut req, &page, route_params).await?;
        Self::index(req, page, structure)
    }

    /// Fills the request's params and builds the page behind its `can_view`.
    async fn structure(
        req: &mut PanelRequest,
        page: &Arc<dyn Page>,
        route_params: &[(String, String)],
    ) -> Result<(String, Node), AdminError> {
        let (params, slug) = page_params(page.path(), route_params);
        req.ctx.params = params;
        if !page.can_view(&req.ctx) {
            return Err(AdminError::forbidden("Forbidden."));
        }
        let structure = page.structure(&S::with_context(req.ctx.clone())).await?;
        Ok((slug, structure))
    }

    fn index(
        req: PanelRequest,
        page: Arc<dyn Page>,
        (slug, structure): (String, Node),
    ) -> Result<Self, AdminError> {
        let registry = PageRegistry::collect(&structure);
        if let Some(message) = registry.duplicate() {
            return Err(AdminError::internal_message(message));
        }
        Ok(Self {
            req,
            page,
            slug,
            structure,
            registry,
        })
    }
}

/// The page's own route parameters (`{post}` of `posts/{post}/edit`) and its filled-in path.
fn page_params(pattern: &str, route: &[(String, String)]) -> (HashMap<String, String>, String) {
    let mut params = HashMap::new();
    let slug = pattern
        .trim_matches('/')
        .split('/')
        .map(|seg| {
            let Some(name) = seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
                return seg.to_string();
            };
            let value = route
                .iter()
                .find(|(k, _)| k == name)
                .map_or_else(String::new, |(_, v)| v.clone());
            params.insert(name.to_string(), value.clone());
            value
        })
        .collect::<Vec<_>>()
        .join("/");
    (params, slug)
}

#[cfg(test)]
mod tests {
    use super::page_params;

    #[test]
    fn fills_the_page_pattern_from_the_route_params() {
        let route = [
            ("post".to_string(), "5".to_string()),
            ("tbtopTable".to_string(), "comments".to_string()),
        ];
        let (params, slug) = page_params("posts/{post}/edit", &route);
        assert_eq!(slug, "posts/5/edit");
        assert_eq!(params.len(), 1);
        assert_eq!(params["post"], "5");
        assert_eq!(page_params("", &route).1, "");
    }
}
