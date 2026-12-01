mod db;
mod pages;

use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use laravel::http::header::HeaderName;
use laravel::http::{HeaderMap, HeaderValue, Request, Response, StatusCode};
use laravel::prelude::*;
use tbtop_admin::{
    AuthUser, Effects, InMemoryNotificationStore, LoginPage, Notification, PanelConfig,
    ProfilePage, TabletopAdmin, TabletopServiceProvider, UserMenuItem, vite_dev_tags,
    vite_manifest_tags,
};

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

fn content_type_for(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("js" | "mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("map") => "application/json; charset=utf-8",
        _ => "application/octet-stream",
    }
}

async fn serve_build_asset(request: Request) -> Response {
    let rel = request
        .path()
        .strip_prefix("/build/")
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
        return Response::new((StatusCode::NOT_FOUND, "Not found"));
    }

    let base_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("public/build");
    let full = base_dir.join(rel_path);
    match std::fs::read(&full) {
        Ok(bytes) => {
            let mut headers = HeaderMap::new();
            headers.insert(
                HeaderName::from_static("content-type"),
                HeaderValue::from_static(content_type_for(&full)),
            );
            headers.insert(
                HeaderName::from_static("cache-control"),
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            );
            Response::new((StatusCode::OK, headers, bytes))
        }
        Err(_) => Response::new((StatusCode::NOT_FOUND, "Not found")),
    }
}

fn build_admin() -> TabletopAdmin {
    let store = Arc::new(BlogStore::open(BlogStore::default_path()));
    let notifications = Arc::new(InMemoryNotificationStore::new());
    notifications.push(Notification {
        id: "welcome-1".into(),
        title: "Tabletop on Laravel for Rust".into(),
        body: Some("SQLite-backed blog demo booted with explicit provider registration.".into()),
        level: "info".into(),
        read: false,
        created_at: "2026-12-01T20:00:00Z".into(),
    });

    let config = PanelConfig::new("admin", "/admin")
        .brand_name("tbtop · rust")
        .style_preset("vega")
        .max_content_width("7xl")
        .environment_indicator("Rust Demo", "success")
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
            ProfilePage::new(|_| Effects::make().notify("Profile updated."))
                .on_update_password(|_| Effects::make().notify("Password updated.")),
        )
        .page(LoginPage::new(|_| {
            Effects::make().notify("Signed in.").redirect("/admin")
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
                route.get("/build/{*path}", serve_build_asset);
            });
        })
        .run()
}
