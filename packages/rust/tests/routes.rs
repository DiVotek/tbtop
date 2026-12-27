//! The panel's routes on Laravel for Rust's router: a page's Inertia response, the table
//! endpoint and its typed query string, page paths with parameters, several panels, the
//! `404` fallback, and page URLs by page type.

mod support;

use std::sync::Arc;

use async_trait::async_trait;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};
use support::InertiaVisit;
use tbtop_admin::prelude::*;

struct PostsPage;

#[async_trait]
impl Page for PostsPage {
    fn path(&self) -> &str {
        "posts"
    }

    fn title(&self) -> &str {
        "Posts"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let first = EditPostPage::url(&s.ctx, &[("post", &1)])?;
        let table = s
            .table("posts")
            .columns([Column::new("title").sortable(), Column::new("status")])
            .filters([s.in_filter("status")]);
        Ok(s.stack((s.display_text(first), table)))
    }
}

struct EditPostPage;

#[async_trait]
impl Page for EditPostPage {
    fn path(&self) -> &str {
        "posts/{post}/edit"
    }

    fn title(&self) -> &str {
        "Edit post"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let post = s.ctx.param("post").unwrap_or_default().to_string();
        Ok(s.stack((s.display_text(format!("Editing {post}")),)))
    }
}

struct StatusPage;

#[async_trait]
impl Page for StatusPage {
    fn path(&self) -> &str {
        "status"
    }

    fn title(&self) -> &str {
        "Status"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.stack((s.display_text("All systems go"),)))
    }
}

struct GreetingPage;

#[async_trait]
impl Page for GreetingPage {
    fn path(&self) -> &str {
        "greeting"
    }

    fn title(&self) -> &str {
        "Greeting"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let region = s.live_region("card").depends_on(["name"]).render_async(
            |deps: Map<String, Value>| async move {
                // Stands in for a database read.
                tokio::task::yield_now().await;
                let name = deps.get("name").and_then(Value::as_str).unwrap_or("nobody");
                Ok(S::new().display_text(format!("Hello, {name}")))
            },
        );
        let form = s
            .form(
                "greet",
                (
                    s.text("name"),
                    FormChild::LiveRegion(region),
                    s.select("city").depends_on(["name"]).creatable_with_deps(
                        [s.text("label").required()],
                        |data: Map<String, Value>, deps: Map<String, Value>| async move {
                            let label = format!("{} for {}", data["label"], deps["name"]);
                            Ok(json!({ "value": "new", "label": label }))
                        },
                    ),
                ),
            )
            .record(json!({ "name": "Ada" }));
        Ok(s.stack((form,)))
    }
}

fn row(id: i64, title: &str, status: &str) -> Map<String, Value> {
    json!({ "id": id, "title": title, "status": status })
        .as_object()
        .cloned()
        .unwrap_or_default()
}

fn admin_panel() -> TabletopAdmin {
    let driver = InMemoryDriver::new().with_table(
        "posts",
        vec![
            row(1, "Alpha", "published"),
            row(2, "Beta", "draft"),
            row(3, "Gamma", "published"),
        ],
    );
    TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin"))
        .driver(Arc::new(driver))
        .page(PostsPage)
        .page(EditPostPage)
        .page(GreetingPage)
}

fn ops_panel() -> TabletopAdmin {
    TabletopAdmin::in_memory(PanelConfig::new("ops", "/ops")).page(StatusPage)
}

fn app() -> laravel::Application {
    support::app([admin_panel(), ops_panel()])
}

#[tokio::test]
async fn a_page_answers_an_inertia_visit_with_its_structure() {
    let app = app();
    let res = app.get("/admin/posts").inertia().await;
    res.assert_ok();
    let page = res.json();
    assert_eq!(page["component"], "admin/page");
    assert_eq!(page["url"], "/admin/posts");
    assert_eq!(page["props"]["slug"], "posts");
    assert_eq!(page["props"]["title"], "Posts");
    let structure = page["props"]["structure"].to_string();
    assert!(structure.contains("/admin/posts/1/edit"), "{structure}");

    let edit = app.get("/admin/posts/7/edit").inertia().await;
    edit.assert_ok();
    assert_eq!(edit.json()["props"]["slug"], "posts/7/edit");
    assert_eq!(edit.json()["props"]["params"]["post"], "7");
    assert!(
        edit.json()["props"]["structure"]
            .to_string()
            .contains("Editing 7")
    );

    let html = app.get("/admin/posts").await;
    html.assert_ok();
    assert!(
        html.text().contains("data-page"),
        "first visit renders the root view"
    );
}

#[tokio::test]
async fn every_panel_serves_its_own_pages() {
    let app = app();
    let ops = app.get("/ops/status").inertia().await;
    ops.assert_ok();
    assert_eq!(ops.json()["props"]["title"], "Status");
    app.get("/ops/posts").inertia().await.assert_status(404);
    app.get("/admin/status").inertia().await.assert_status(404);
}

#[tokio::test]
async fn the_table_endpoint_answers_its_typed_query() {
    let app = app();
    let res = app
        .get(
            "/admin/posts/tables/posts?sort=title&dir=desc&perPage=2&filters%5Bstatus%5D=published",
        )
        .await;
    res.assert_ok();
    let data = &res.json()["data"];
    assert_eq!(data["total"], 2);
    assert_eq!(data["perPage"], 2);
    assert_eq!(data["data"][0]["title"], "Gamma");
    assert_eq!(data["data"][1]["title"], "Alpha");
}

#[tokio::test]
async fn a_malformed_or_undeclared_table_param_is_a_400() {
    let app = app();
    for query in [
        "page=abc",
        "dir=sideways",
        "perPage=0",
        "filters%5Bsecret%5D=1",
        "colSearch%5Btitle%5D=a",
    ] {
        let res = app.get(format!("/admin/posts/tables/posts?{query}")).await;
        assert_eq!(res.status(), 400, "{query}: {}", res.text());
    }
    app.get("/admin/posts/tables/nope").await.assert_status(404);
    // An undeclared sort is ignored for the default sort, as PHP's `TableSortApplier`.
    let unsorted = app.get("/admin/posts/tables/posts?sort=status").await;
    unsorted.assert_ok();
    let plain = app.get("/admin/posts/tables/posts").await;
    assert_eq!(unsorted.json(), plain.json());
}

#[tokio::test]
async fn an_unknown_path_renders_the_404_page() {
    let app = app();
    let page = app.get("/admin/nowhere").inertia().await;
    page.assert_status(404);
    assert_eq!(page.json()["component"], "admin/error");

    let json = app
        .get("/admin/nowhere")
        .header("accept", "application/json")
        .await;
    json.assert_status(404);
    assert_eq!(json.json()["message"], "Not Found");
}

#[test]
fn page_urls_resolve_by_page_type_within_the_panel() {
    let admin = admin_panel();
    assert_eq!(
        admin.url_for::<EditPostPage>(&[("post", &"a/b")]).unwrap(),
        "/admin/posts/a%2Fb/edit"
    );
    assert_eq!(admin.url_for::<PostsPage>(&[]).unwrap(), "/admin/posts");
    assert!(matches!(
        admin.url_for::<EditPostPage>(&[]),
        Err(PageUrlError::MissingParam { .. })
    ));
    assert!(matches!(
        admin.url_for::<StatusPage>(&[]),
        Err(PageUrlError::NotRegistered(_))
    ));
}

#[tokio::test]
async fn an_async_live_region_renders_with_the_record_then_per_change() {
    let app = app();
    let page = app.get("/admin/greeting").inertia().await;
    page.assert_ok();
    let structure = page.json()["props"]["structure"].to_string();
    assert!(structure.contains("Hello, Ada"), "{structure}");

    let res = app
        .post("/admin/greeting/live-region/card")
        .json(json!({ "deps": { "name": "Grace" } }))
        .await;
    res.assert_ok();
    assert!(res.json()["nodes"].to_string().contains("Hello, Grace"));
}

#[tokio::test]
async fn a_creatable_handler_gets_the_validated_fields_and_the_deps() {
    let app = app();
    let created = app
        .post("/admin/greeting/select-create/city")
        .json(json!({ "label": "Lviv", "deps": { "name": "Ada" } }))
        .await;
    created.assert_ok();
    assert_eq!(created.json()["label"], r#""Lviv" for "Ada""#);

    // A multi-value parent reaches the closure as its list.
    let listed = app
        .post("/admin/greeting/select-create/city")
        .json(json!({ "label": "Lviv", "deps": { "name": ["Ada", "Bo"] } }))
        .await;
    listed.assert_ok();
    assert_eq!(listed.json()["label"], r#""Lviv" for ["Ada","Bo"]"#);

    app.post("/admin/greeting/select-create/city")
        .json(json!({ "deps": { "name": "Ada" } }))
        .await
        .assert_status(422);
}
