//! A page whose structure loads a record that is not there answers the panel's 404 page on a
//! visit, not raw JSON Inertia rejects — as `ModelNotFoundException` does in PHP.

mod support;

use async_trait::async_trait;
use laravel::testing::prelude::*;
use support::InertiaVisit;
use tbtop_admin::prelude::*;

struct MonitorPage;

#[async_trait]
impl Page for MonitorPage {
    fn path(&self) -> &str {
        "monitors/{monitor}"
    }

    fn title(&self) -> &str {
        "Monitor"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        // What `Monitor::find_or_fail(id).await?` returns for a missing row.
        Err(laravel::Error::from(laravel::db::RecordNotFound))?;
        Ok(s.stack((s.display_text("unreachable"),)))
    }
}

struct GonePage;

#[async_trait]
impl Page for GonePage {
    fn path(&self) -> &str {
        "gone/{id}"
    }

    fn title(&self) -> &str {
        "Gone"
    }

    async fn structure(&self, _s: &S) -> Result<Node, AdminError> {
        Err(AdminError::not_found("No such thing."))
    }
}

fn app() -> laravel::Application {
    support::app([
        TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin"))
            .page(MonitorPage)
            .page(GonePage),
    ])
}

#[tokio::test]
async fn a_missing_record_on_a_visit_is_the_404_page() {
    let app = app();
    for path in ["/admin/monitors/999", "/admin/gone/1"] {
        let page = app.get(path).inertia().await;
        page.assert_status(404);
        assert_eq!(page.json()["component"], "admin/error", "{path}");
        assert_eq!(page.json()["props"]["status"], 404, "{path}");
    }
}

#[tokio::test]
async fn a_json_request_keeps_the_json_404() {
    let app = app();
    let json = app
        .get("/admin/monitors/999")
        .header("accept", "application/json")
        .await;
    json.assert_status(404);
    assert_eq!(json.json()["message"], "No query results.");
}
