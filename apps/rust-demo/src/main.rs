mod pages;

use std::process::ExitCode;
use std::sync::Arc;

use laravel::prelude::*;
use tbtop_admin::{
    AuthUser, InMemoryNotificationStore, Notification, PanelConfig, TabletopAdmin,
    TabletopServiceProvider,
};

use crate::pages::{DashboardPage, PostsPage, seed_driver};

fn build_admin() -> TabletopAdmin {
    let driver = seed_driver();
    let notifications = Arc::new(InMemoryNotificationStore::new());
    notifications.push(Notification {
        id: "welcome-1".into(),
        title: "Tabletop on Laravel for Rust".into(),
        body: Some("Panel booted with explicit provider registration.".into()),
        level: "info".into(),
        read: false,
        created_at: "2026-12-01T20:00:00Z".into(),
    });

    let config = PanelConfig::new("admin", "/admin")
        .brand_name("Tabletop Rust Demo")
        .locales(["en", "uk"])
        .content_locales(["en", "uk"]);

    TabletopAdmin::new(config)
        .driver(driver.clone())
        .notifications(notifications)
        .resolve_user(|headers| {
            let name = headers
                .get("x-tbtop-user")
                .cloned()
                .unwrap_or_else(|| "Admin User".into());
            Some(AuthUser::new("1", name, "admin@admin.com"))
        })
        .page(DashboardPage {
            driver: driver.clone(),
        })
        .page(PostsPage { driver })
}

fn main() -> ExitCode {
    let admin = build_admin();

    Application::configure()
        .with_providers(move |providers| {
            providers.add(TabletopServiceProvider::new(admin));
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/", || async { Redirect::to("/admin") });
            });
        })
        .run()
}
