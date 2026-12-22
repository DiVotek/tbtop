//! A table's tabs scope every read of it (PHP `TableQuery::resolveTab`): the rows, the
//! summaries, the export and a bulk action run on every matching row. No `tab` applies the
//! first declared tab, an unknown name is a `422`.

use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};
use tbtop_admin::prelude::*;

mod support;
use laravel::testing::MakesHttpRequests;
use support::User;

type Picked = Arc<Mutex<Vec<Value>>>;

struct LogPage {
    picked: Picked,
}

#[async_trait]
impl Page for LogPage {
    fn path(&self) -> &str {
        "log"
    }

    fn title(&self) -> &str {
        "Log"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let picked = self.picked.clone();
        let hide = s.action("hide").on_selection(move |ctx: SelectionCtx| {
            *picked.lock().expect("lock") = ctx.selection;
            async { Ok(Effects::new()) }
        });
        let table = s
            .table("log")
            .columns([
                Column::new("url").label("URL"),
                Column::new("hits")
                    .label("Hits")
                    .summarize([Summary::sum()]),
            ])
            .tabs([
                Tab::new("active").where_eq("hidden", false),
                Tab::new("hidden").where_eq("hidden", true),
            ])
            .header_actions([s.export_action("log")])
            .bulk_actions([hide]);
        Ok(table.into_node())
    }
}

fn rows() -> Vec<Map<String, Value>> {
    let row = |id: i64, url: &str, hits: i64, hidden: bool| {
        json!({ "id": id, "url": url, "hits": hits, "hidden": hidden })
            .as_object()
            .cloned()
            .expect("row")
    };
    vec![
        row(1, "/a", 3, false),
        row(2, "/b", 5, true),
        row(3, "/c", 7, false),
    ]
}

fn app() -> (laravel::Application, Picked) {
    let picked = Picked::default();
    let driver = Arc::new(InMemoryDriver::new().with_table("log", rows()));
    let admin = TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin"))
        .driver(driver)
        .page(LogPage {
            picked: picked.clone(),
        });
    (support::app([admin]), picked)
}

fn user() -> User {
    User::new(1, "Admin", "admin@example.com")
}

#[tokio::test]
async fn without_a_tab_the_first_declared_tab_applies() {
    let (app, _) = app();
    let res = app.get("/admin/log/tables/log").acting_as(&user()).await;
    res.assert_ok();
    let page = res.json()["data"].clone();
    assert_eq!(page["total"], json!(2));
    let urls: Vec<_> = page["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["url"].clone())
        .collect();
    assert_eq!(urls, [json!("/a"), json!("/c")]);
    assert_eq!(page["summaries"]["hits"], json!([10]));

    let hidden = app
        .get("/admin/log/tables/log?tab=hidden")
        .acting_as(&user())
        .await;
    assert_eq!(hidden.json()["data"]["total"], json!(1));
    assert_eq!(hidden.json()["data"]["summaries"]["hits"], json!([5]));
}

#[tokio::test]
async fn an_unknown_tab_is_unprocessable() {
    let (app, _) = app();
    let res = app
        .get("/admin/log/tables/log?tab=archived")
        .acting_as(&user())
        .await;
    res.assert_status(422);
    assert_eq!(
        res.json()["message"],
        json!("Unknown tab \"archived\" for table \"log\".")
    );
    app.get("/admin/log/tables/log/export/export?format=csv&tab=archived")
        .acting_as(&user())
        .await
        .assert_status(422);
}

#[tokio::test]
async fn export_without_a_tab_holds_the_first_tabs_rows() {
    let (app, _) = app();
    let res = app
        .get("/admin/log/tables/log/export/export?format=csv")
        .acting_as(&user())
        .await;
    res.assert_ok();
    let csv = res.text();
    let lines: Vec<_> = csv.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!(lines, ["URL,Hits", "/a,3", "/c,7"]);
}

#[tokio::test]
async fn a_bulk_action_on_every_matching_row_replays_the_tables_tab() {
    let (app, picked) = app();
    let run = |query: Value| {
        app.post("/admin/log/actions/hide")
            .acting_as(&user())
            .json(json!({ "payload": {
                "selection": [1],
                "bulk": { "table": "log", "all": true, "query": query },
            } }))
    };
    run(json!("")).await.assert_ok();
    assert_eq!(*picked.lock().unwrap(), [json!(1), json!(3)]);

    run(json!("tab=hidden")).await.assert_ok();
    assert_eq!(*picked.lock().unwrap(), [json!(2)]);

    run(json!("tab=archived")).await.assert_status(422);

    // Only the checked rows when the user didn't pick them all.
    app.post("/admin/log/actions/hide")
        .acting_as(&user())
        .json(json!({ "payload": { "selection": [3], "bulk": { "table": "log", "all": false } } }))
        .await
        .assert_ok();
    assert_eq!(*picked.lock().unwrap(), [json!(3)]);
}
