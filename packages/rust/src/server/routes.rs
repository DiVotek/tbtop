//! One route per row of `docs/ai/wiring.md`, registered in Laravel for Rust's router.
//!
//! Every panel is a route group under its prefix with two middleware: [`SetCurrentPanel`]
//! (guard, session locale, URL signer) and the panel's Inertia adapter. Each page gets its
//! own routes, bound to it by [`BindPage`]; a page path's parameters (`posts/{post}/edit`)
//! are router parameters. The router has no route names, so PHP's `tbtop.{panel}.…` names
//! have no counterpart here. Routes the host adds with [`TabletopAdmin::routes`] sit in the
//! same group behind [`RequirePanelUser`].

use std::sync::Arc;

use laravel::inertia;
use laravel::routing::{RouteGroup, Router};

use super::admin::TabletopAdmin;
use super::context::{BindPage, GuardResolver, RequirePanelUser, SetCurrentPanel};
use super::inertia::PanelInertia;
use super::panel::Page;
use super::{actions, fields, forms, media, notifications, pages, session, tables, uploads};

/// Opts a route group out of one middleware type
/// ([`TabletopServiceProvider::without_middleware`](crate::TabletopServiceProvider::without_middleware)).
pub(crate) type Exclude = for<'a> fn(RouteGroup<'a>) -> RouteGroup<'a>;

pub(crate) fn exclude<M: 'static>(group: RouteGroup<'_>) -> RouteGroup<'_> {
    group.without_middleware::<M>()
}

/// Registers `admin`'s routes on `route` (the `web` group), without the `excluded` middleware.
pub(crate) fn register(
    route: &mut Router,
    admin: &Arc<TabletopAdmin>,
    guard: Option<GuardResolver>,
    excluded: &[Exclude],
) {
    let config = Arc::new(admin.config.clone());
    let group = excluded
        .iter()
        .fold(route.prefix(&admin.config.prefix), |group, exclude| {
            exclude(group)
        });
    group
        .middleware(SetCurrentPanel::new(Arc::clone(admin), guard))
        .middleware(inertia::middleware(PanelInertia::new(config)))
        .group(|route| {
            panel_routes(route);
            route.middleware(RequirePanelUser).group(|route| {
                for routes in &admin.routes {
                    routes(route);
                }
            });
            for page in &admin.pages {
                page_routes(route, page);
            }
            let has_root_page = admin
                .pages
                .iter()
                .any(|p| p.path().trim_matches('/').is_empty());
            if !has_root_page {
                route.get("/", pages::home);
            }
            route.fallback(pages::fallback);
        });
}

/// Locale, logout, notifications and the media manager.
fn panel_routes(route: &mut Router) {
    route.post("/locale", session::locale);
    route.post("/logout", session::logout);

    route.get("/api/notifications", notifications::index);
    route.delete("/api/notifications", notifications::clear);
    route.post(
        "/api/notifications/{notification}/read",
        notifications::mark_read,
    );
    route.delete("/api/notifications/{notification}", notifications::destroy);

    route.get("/api/media", media::api::index);
    route.post("/api/media/upload", media::api::upload);
    route.post("/api/media/import-url", media::api::import_url);
    route.get("/api/media/folders", media::api::folders);
    route.post("/api/media/folders", media::api::create_folder);
    route.patch("/api/media/folders/{id}", media::api::update_folder);
    route.delete("/api/media/folders/{id}", media::api::destroy_folder);
    route.get("/api/media/{id}", media::api::show);
    route.patch("/api/media/{id}", media::api::update);
    route.delete("/api/media/{id}", media::api::destroy);
    route.get("/api/media/{id}/download", media::api::download);
    route.post("/api/media/{id}/replace", media::api::replace);
}

/// The page itself and its page-scoped endpoints.
fn page_routes(route: &mut Router, page: &Arc<dyn Page>) {
    let base = page.path().trim_matches('/').to_string();
    let at = |suffix: &str| match (base.is_empty(), suffix.is_empty()) {
        (true, true) => "/".to_string(),
        (true, false) => format!("/{suffix}"),
        (false, true) => format!("/{base}"),
        (false, false) => format!("/{base}/{suffix}"),
    };
    let bind = || BindPage(Arc::clone(page), false);

    route
        .get(&at(""), pages::show)
        .middleware(BindPage(Arc::clone(page), true));
    route
        .post(&at("forms/{tbtopForm}"), forms::submit)
        .middleware(bind());
    route
        .post(&at("actions/{tbtopAction}"), actions::run)
        .middleware(bind());
    route
        .post(&at("actions/{tbtopAction}/data"), actions::data)
        .middleware(bind());
    route
        .get(&at("tables/{tbtopTable}"), tables::index)
        .middleware(bind());
    route
        .post(&at("tables/{tbtopTable}/reorder"), tables::cells::reorder)
        .middleware(bind());
    route
        .get(
            &at("tables/{tbtopTable}/export/{tbtopAction}"),
            tables::export::download,
        )
        .middleware(bind());
    route
        .post(
            &at("tables/{tbtopTable}/filters/{tbtopFilter}/options"),
            fields::filter_options,
        )
        .middleware(bind());
    route
        .post(
            &at("cells/{tbtopTable}/{tbtopColumn}"),
            tables::cells::update,
        )
        .middleware(bind());
    route
        .get(&at("data/{tbtopData}"), fields::data)
        .middleware(bind());
    route
        .post(&at("select-options/{tbtopField}"), fields::options)
        .middleware(bind());
    route
        .post(&at("relation-search/{tbtopField}"), fields::options)
        .middleware(bind());
    route
        .post(&at("select-create/{tbtopField}"), fields::create)
        .middleware(bind());
    route
        .post(&at("relation-create/{tbtopField}"), fields::create)
        .middleware(bind());
    route
        .post(
            &at("daterange-ranges/{tbtopField}"),
            fields::daterange_ranges,
        )
        .middleware(bind());
    route
        .post(&at("live-region/{tbtopRegion}"), fields::live_region)
        .middleware(bind());
    route
        .post(&at("uploads/{tbtopField}"), uploads::store)
        .middleware(bind());
    route
        .get(&at("uploads/{tbtopField}/view"), uploads::view)
        .middleware(bind());
}
