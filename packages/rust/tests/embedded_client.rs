//! A panel renders with the client this crate embeds (the build of
//! `packages/client/standalone`): its root view loads the bundle from `/vendor/tbtop-admin/`,
//! which the provider serves, so the host needs no Vite build. `host_client()` opts out.

use laravel::testing::prelude::*;
use tbtop_admin::prelude::{
    AdminError, Node, Page, PanelConfig, S, TabletopAdmin, TabletopServiceProvider,
};

struct Dashboard;

#[async_trait::async_trait]
impl Page for Dashboard {
    fn path(&self) -> &str {
        ""
    }

    fn title(&self) -> &str {
        "Dashboard"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.stack((s.heading("Dashboard"),)))
    }
}

fn app(config: PanelConfig) -> laravel::Application {
    let admin = TabletopAdmin::in_memory(config).page(Dashboard);

    laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(move |providers| {
            providers.add(TabletopServiceProvider::new(admin));
        })
        .create()
}

/// The `src`/`href` URLs under `/vendor/tbtop-admin/` in `html`, without their `?id=`.
fn vendor_urls(html: &str) -> Vec<String> {
    html.split('"')
        .filter_map(|part| {
            part.split_once("/vendor/tbtop-admin/")
                .map(|(_, rest)| rest)
        })
        .map(|rest| rest.split('?').next().unwrap_or(rest).to_owned())
        .filter(|path| path.ends_with(".js") || path.ends_with(".css"))
        .collect()
}

#[tokio::test]
async fn the_root_view_loads_the_embedded_client_and_the_app_serves_it() {
    let app = app(PanelConfig::new("admin", "/admin"));

    let page = app.get("/admin").await;
    page.assert_status(200);
    let html = page.text();
    assert!(html.contains("<script type=\"importmap\">"), "{html}");
    assert!(html.contains("\"@tbtop/inertia-admin\":"), "{html}");
    let urls = vendor_urls(&html);
    assert!(
        urls.iter()
            .any(|u| u.starts_with("assets/app-") && u.ends_with(".css")),
        "{urls:?}"
    );
    assert!(
        urls.iter()
            .any(|u| u.starts_with("assets/app-") && u.ends_with(".js")),
        "{urls:?}"
    );

    for path in urls {
        let asset = app.get(&format!("/vendor/tbtop-admin/{path}")).await;
        asset.assert_status(200);
        assert!(!asset.text().is_empty(), "{path} is empty");
    }
}

#[tokio::test]
async fn a_host_client_panel_adds_no_client_tags() {
    let app = app(PanelConfig::new("admin", "/admin")
        .host_client()
        .head_html("<script type=\"module\" src=\"/build/host.js\"></script>"));

    let html = app.get("/admin").await.text();
    assert!(!html.contains("importmap"), "{html}");
    assert!(vendor_urls(&html).is_empty(), "{html}");
    assert!(html.contains("/build/host.js"));
    app.get("/vendor/tbtop-admin/importmap.json")
        .await
        .assert_status(404);
}
