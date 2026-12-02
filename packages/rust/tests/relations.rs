//! Relation columns through the table endpoints: the related value under its flat row key
//! (`author.name`), sort, search and export, and nothing else of the related row.

use std::sync::Arc;

use serde_json::{Map, Value, json};
use tbtop_admin::prelude::*;

mod support;
use laravel::testing::MakesHttpRequests;
use support::{InertiaVisit, User};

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
        let author = RelationLink::belongs_to("author", "users", "author_id", "id");
        Ok(s.table("posts")
            .columns([
                Column::new("title").label("Title"),
                Column::related_via(author, "name")
                    .label("Author")
                    .sortable()
                    .searchable(),
            ])
            .header_actions([s.export_action("posts")])
            .into_node())
    }
}

fn rows(values: Value) -> Vec<Map<String, Value>> {
    values
        .as_array()
        .expect("rows")
        .iter()
        .map(|row| row.as_object().cloned().expect("row"))
        .collect()
}

fn app() -> laravel::Application {
    let driver = InMemoryDriver::new()
        .with_table(
            "posts",
            rows(json!([
                { "id": 1, "title": "One", "author_id": 1 },
                { "id": 2, "title": "Two", "author_id": 2 },
                { "id": 3, "title": "Three", "author_id": null },
            ])),
        )
        .with_table(
            "users",
            rows(json!([
                { "id": 1, "name": "Zed", "password": "$2y$secret" },
                { "id": 2, "name": "Ann", "password": "$2y$secret" },
            ])),
        );
    let admin = TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin"))
        .driver(Arc::new(driver))
        .page(PostsPage);
    support::app([admin])
}

fn user() -> User {
    User::new(1, "Admin", "admin@example.com")
}

#[tokio::test]
async fn the_related_value_rides_under_its_flat_key() {
    let app = app();
    let res = app
        .get("/admin/posts/tables/posts")
        .acting_as(&user())
        .await;
    res.assert_ok();
    assert_eq!(
        res.json()["data"]["data"],
        json!([
            { "id": 1, "_key": 1, "title": "One", "author.name": "Zed" },
            { "id": 2, "_key": 2, "title": "Two", "author.name": "Ann" },
            { "id": 3, "_key": 3, "title": "Three", "author.name": null },
        ])
    );
    assert!(!res.text().contains("secret"));
}

#[tokio::test]
async fn the_table_sorts_and_searches_by_the_related_value() {
    let app = app();
    let titles = |res: &laravel::testing::TestResponse| {
        res.json()["data"]["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["title"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    let asc = app
        .get("/admin/posts/tables/posts?sort=author.name&dir=asc")
        .acting_as(&user())
        .await;
    assert_eq!(titles(&asc), ["Three", "Two", "One"]);
    let desc = app
        .get("/admin/posts/tables/posts?sort=author.name&dir=desc")
        .acting_as(&user())
        .await;
    assert_eq!(titles(&desc), ["One", "Two", "Three"]);
    let found = app
        .get("/admin/posts/tables/posts?search=ann")
        .acting_as(&user())
        .await;
    assert_eq!(titles(&found), ["Two"]);
}

#[tokio::test]
async fn export_writes_the_related_value() {
    let app = app();
    let res = app
        .get("/admin/posts/tables/posts/export/export?format=csv")
        .acting_as(&user())
        .await;
    res.assert_ok();
    let csv = res.text();
    let mut lines = csv.trim_start_matches('\u{feff}').lines();
    assert_eq!(lines.next(), Some("Title,Author"));
    assert_eq!(lines.next(), Some("One,Zed"));
}

/// A host driver that loads no relations: it keeps `QueryDriver::check`'s default.
struct PlainDriver(InMemoryDriver);

#[async_trait]
impl QueryDriver for PlainDriver {
    async fn query(
        &self,
        source: &TableSource,
        query: &TableQuery,
    ) -> Result<QueryResult, DriverError> {
        self.0.query(source, query).await
    }

    async fn update_row(
        &self,
        source: &TableSource,
        id: &Value,
        patch: &Map<String, Value>,
    ) -> Result<(), DriverError> {
        self.0.update_row(source, id, patch).await
    }
}

#[tokio::test]
async fn a_driver_without_relations_fails_when_the_page_renders() {
    let driver = PlainDriver(InMemoryDriver::new().with_table("posts", Vec::new()));
    let admin = TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin"))
        .driver(Arc::new(driver))
        .page(PostsPage);
    let app = support::app([admin]);
    app.get("/admin/posts")
        .acting_as(&user())
        .inertia()
        .await
        .assert_status(500);
}

#[tokio::test]
async fn a_relation_to_a_missing_collection_fails_when_the_page_renders() {
    let driver = InMemoryDriver::new().with_table("posts", Vec::new());
    let admin = TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin"))
        .driver(Arc::new(driver))
        .page(PostsPage);
    let app = support::app([admin]);
    app.get("/admin/posts")
        .acting_as(&user())
        .inertia()
        .await
        .assert_status(500);
    // With the related collection the page renders.
    app_page_renders().await;
}

async fn app_page_renders() {
    app()
        .get("/admin/posts")
        .acting_as(&user())
        .inertia()
        .await
        .assert_ok();
}
