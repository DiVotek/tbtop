mod db;
mod pages;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use laravel::http::{Request, Response};
use laravel::prelude::*;
use tbtop_admin::prelude::{
    AuthUser, Color, Effects, InMemoryNotificationStore, LoginPage, MaxWidth, Notification,
    PanelConfig, ProfilePage, StylePreset, TabletopAdmin, TabletopServiceProvider, UserMenuItem,
    serve_vite_asset,
};
use tbtop_admin::server::{vite_dev_tags, vite_manifest_tags};

use crate::db::BlogStore;
use crate::pages::{DashboardPage, PostCreatePage, PostDetailPage, PostEditPage, PostsIndexPage};

fn resolve_vite_head() -> String {
    if let Ok(dev_server) = std::env::var("VITE_DEV_SERVER")
        && !dev_server.trim().is_empty()
    {
        return vite_dev_tags(&dev_server, "src/client.tsx");
    }

    let manifest =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("public/build/.vite/manifest.json");
    match vite_manifest_tags(&manifest, "src/client.tsx", "/build/") {
        Ok(tags) => tags,
        Err(_) => vite_dev_tags("http://localhost:5174", "src/client.tsx"),
    }
}

async fn handle_build_asset(request: Request) -> Response {
    let build_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("public/build");
    serve_vite_asset(build_dir, "/build/", &request)
}

fn build_admin() -> TabletopAdmin {
    let store = Arc::new(BlogStore::open(BlogStore::default_path()));
    let notifications = Arc::new(InMemoryNotificationStore::new());
    notifications.push(
        Notification::new("welcome-1", "Tabletop on Laravel for Rust")
            .body("SQLite-backed blog demo booted with explicit provider registration.")
            .color(Color::Info)
            .created_at("2026-12-01T20:00:00Z"),
    );

    let config = PanelConfig::new("admin", "/admin")
        .brand_name("tbtop · rust")
        .style_preset(StylePreset::Vega)
        .max_content_width(MaxWidth::Xl7)
        .environment_indicator("Rust Demo", Color::Success)
        .user_menu_items([UserMenuItem {
            label: "Profile".into(),
            href: "/admin/profile".into(),
            icon: Some("user".into()),
            new_tab: false,
        }])
        .locales(["en", "uk"])
        .content_locales(["en", "uk"])
        .head_html(resolve_vite_head());

    TabletopAdmin::new(config)
        .driver(store.clone())
        .notifications(notifications)
        .resolve_user(|headers| {
            let name = headers
                .get("x-tbtop-user")
                .cloned()
                .unwrap_or_else(|| "Admin User".into());
            Some(AuthUser::new("1", name, "admin@admin.com"))
        })
        .page(DashboardPage {
            store: store.clone(),
        })
        .page(PostsIndexPage {
            store: store.clone(),
        })
        .page(PostCreatePage {
            store: store.clone(),
        })
        .page(PostEditPage {
            store: store.clone(),
        })
        .page(PostDetailPage { store })
        .page(
            ProfilePage::new(|_| Effects::new().notify("Profile updated."))
                .on_update_password(|_| Effects::new().notify("Password updated.")),
        )
        .page(LoginPage::new(|_| {
            Effects::new().notify("Signed in.").redirect("/admin")
        }))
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
                route.get("/build/{*path}", handle_build_asset);
            });
        })
        .run()
}
