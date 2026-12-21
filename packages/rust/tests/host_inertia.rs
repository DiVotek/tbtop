//! A host app (the `laravel new --rust` skeleton) puts its own Inertia middleware on the
//! `web` group, so it wraps the panel's routes too. Its version is the Vite manifest hash;
//! the panel's must be the same, or every visit inside the panel answers 409.

use laravel::inertia;
use laravel::testing::prelude::*;
use tbtop_admin::prelude::{
    AdminError, Node, Page, PanelConfig, S, TabletopAdmin, TabletopServiceProvider,
};

/// The skeleton's `HandleInertiaRequests`: every default, so its version is the manifest hash.
struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {}

struct Dashboard;

#[async_trait::async_trait]
impl Page for Dashboard {
    fn path(&self) -> &str {
        "/dash"
    }

    fn title(&self) -> &str {
        "Dashboard"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.stack((s.heading("Dashboard"),)))
    }
}

/// The host has a Vite build: `tests/fixtures/host-app/public/build/manifest.json`.
fn app(config: PanelConfig) -> laravel::Application {
    let admin = TabletopAdmin::in_memory(config).page(Dashboard);

    laravel::Application::configure()
        .for_testing(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/host-app"
        ))
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .with_providers(move |providers| {
            providers.add(TabletopServiceProvider::new(admin));
        })
        .create()
}

#[tokio::test]
async fn the_panel_sends_the_host_manifest_hash_so_its_visits_pass_the_host_middleware() {
    let app = app(PanelConfig::new("admin", "/admin"));

    // The first visit is a plain GET: the page object rides in the HTML.
    let first = app.get("/admin/dash").await;
    first.assert_status(200);
    let html = first.text();
    let version = page_version(&html).expect("the page carries a version");
    assert!(!version.is_empty(), "the version is the manifest hash");
    assert_ne!(version, "1");

    // The client echoes the version on its next visit: the host's middleware lets it through.
    app.get("/admin/dash")
        .header("x-inertia", "true")
        .header("x-inertia-version", &version)
        .await
        .assert_status(200);
}

#[tokio::test]
async fn a_pinned_version_the_host_does_not_share_is_a_409() {
    let app = app(PanelConfig::new("admin", "/admin").inertia_version("1"));

    app.get("/admin/dash")
        .header("x-inertia", "true")
        .header("x-inertia-version", "1")
        .await
        .assert_status(409);
}

/// The `version` of the page object the root view embeds (JSON in a script or an attribute).
fn page_version(html: &str) -> Option<String> {
    let html = html.replace("&quot;", "\"");
    let start = html.find("\"version\":\"")? + "\"version\":\"".len();
    let len = html[start..].find('"')?;
    Some(html[start..start + len].to_owned())
}

/// How many requests the host middleware below has seen.
static HOST_RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A host Inertia middleware that counts the requests it wraps.
struct CountsRequests;

impl inertia::Middleware for CountsRequests {
    async fn share(&self, _request: &laravel::http::Request) -> laravel::Result<inertia::Props> {
        HOST_RUNS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(inertia::Props::default())
    }
}

fn app_with(exclude: bool) -> laravel::Application {
    let admin = TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin")).page(Dashboard);
    let provider = TabletopServiceProvider::new(admin);
    let provider = if exclude {
        provider.without_middleware::<CountsRequests>()
    } else {
        provider
    };
    laravel::Application::configure()
        .for_testing(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/host-app"
        ))
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(CountsRequests));
            });
        })
        .with_providers(move |providers| {
            providers.add(provider);
        })
        .create()
}

#[tokio::test]
async fn without_middleware_keeps_the_host_inertia_middleware_off_the_panel() {
    use std::sync::atomic::Ordering;
    // Wrapped by the host's middleware, a panel request runs a second Inertia layer, which
    // takes flashed validation errors before the panel's.
    app_with(false).get("/admin/dash").await.assert_status(200);
    let wrapped = HOST_RUNS.load(Ordering::SeqCst);
    assert!(wrapped > 0);

    app_with(true).get("/admin/dash").await.assert_status(200);
    assert_eq!(
        HOST_RUNS.load(Ordering::SeqCst),
        wrapped,
        "the panel runs only its own"
    );
}
