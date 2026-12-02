//! Navigation badges: `Page::nav_badge` is awaited per request with the render context.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};
use tbtop_admin::prelude::*;

mod support;
use laravel::testing::MakesHttpRequests;
use support::{InertiaVisit, User};

/// Counts its rows for the badge, as a page counting new leads from the database would.
struct LeadsPage {
    driver: Arc<InMemoryDriver>,
    calls: Arc<AtomicUsize>,
}

#[async_trait]
impl Page for LeadsPage {
    fn path(&self) -> &str {
        "leads"
    }

    fn title(&self) -> &str {
        "Leads"
    }

    async fn nav_badge(&self, ctx: &RenderContext) -> Result<Option<NavBadge>, AdminError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        assert!(ctx.user.is_some(), "the badge sees the request's user");
        let mut new = TableQuery::new();
        new.clauses.push(Clause::Eq {
            field: "status".into(),
            value: json!("new"),
        });
        let count = self.driver.count(&"leads".into(), &new).await?;
        Ok((count > 0).then(|| NavBadge::new(count).color(Color::Danger)))
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.display_text("Leads").into_node())
    }
}

struct BrokenBadgePage;

#[async_trait]
impl Page for BrokenBadgePage {
    fn path(&self) -> &str {
        "broken"
    }

    fn title(&self) -> &str {
        "Broken"
    }

    async fn nav_badge(&self, _ctx: &RenderContext) -> Result<Option<NavBadge>, AdminError> {
        Err(AdminError::internal_message("database is down"))
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.display_text("Broken").into_node())
    }
}

struct PlainPage;

#[async_trait]
impl Page for PlainPage {
    fn path(&self) -> &str {
        "plain"
    }

    fn title(&self) -> &str {
        "Plain"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.display_text("Plain").into_node())
    }
}

#[tokio::test]
async fn badges_are_awaited_and_a_failing_one_is_left_out() {
    let rows = ["new", "new", "processed"]
        .iter()
        .enumerate()
        .map(|(id, status)| {
            json!({ "id": id + 1, "status": status })
                .as_object()
                .cloned()
                .expect("row")
        })
        .collect();
    let driver = Arc::new(InMemoryDriver::new().with_table("leads", rows));
    let calls = Arc::new(AtomicUsize::new(0));
    let admin = TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin"))
        .driver(driver.clone())
        .page(LeadsPage {
            driver,
            calls: calls.clone(),
        })
        .page(BrokenBadgePage)
        .page(PlainPage);
    let app = support::app([admin]);
    let user = User::new(1, "Admin", "admin@example.com");

    let res = app.get("/admin/plain").inertia().acting_as(&user).await;
    res.assert_ok();
    let props = res.json()["props"].clone();
    let items = props["tbtop"]["nav"][0]["items"].clone();
    let item = |label: &str| -> Value {
        items
            .as_array()
            .expect("items")
            .iter()
            .find(|i| i["label"] == label)
            .cloned()
            .expect("nav item")
    };
    assert_eq!(item("Leads")["badge"], json!("2"));
    assert_eq!(item("Leads")["badgeColor"], json!("danger"));
    assert!(item("Broken").get("badge").is_none());
    assert!(item("Plain").get("badge").is_none());
    assert_eq!(props["navigation"][0]["badgeColor"], json!("danger"));
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "one badge pass per request"
    );
}
