//! Table columns: the wire of every column option (schema + typed model) and the rows the
//! table endpoints answer (PHP `ColumnProjection` parity).

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use tbtop_admin::prelude::*;

mod support;
use laravel::testing::MakesHttpRequests;
use support::User;

fn validator() -> jsonschema::Validator {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("packages dir")
        .join("contracts/structure.schema.json");
    let schema: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("schema")).expect("json");
    jsonschema::validator_for(&schema).expect("compile schema")
}

fn columns() -> Vec<Column> {
    vec![
        Column::new("title")
            .label("Title")
            .searchable()
            .sortable()
            .sort_by("title_sort")
            .toggleable()
            .align(ColumnAlign::Left)
            .icon("file")
            .wrap()
            .tooltip("The headline")
            .uppercase()
            .translatable(),
        Column::new("created_at")
            .date("d.m.Y")
            .hidden_by_default()
            .tooltip_using(|row| row["created_at"].as_str().map(String::from)),
        Column::new("updated_at")
            .datetime("d.m.Y H:i")
            .truncate()
            .description_using(|row| Some(format!("by {}", row["author"].as_str()?)))
            .uses(["author"]),
        Column::new("views").decimals(0).align(ColumnAlign::Right),
        Column::new("active").boolean_with(
            BooleanDisplay::new()
                .true_icon("check")
                .false_icon("x")
                .true_color(Color::Success)
                .false_color(Color::Danger),
        ),
        Column::new("flag").boolean(),
        Column::new("state").icon_map([
            ("ok", IconMapSpec::new("check", Some("success"))),
            ("bad", IconMapSpec::new("x", None)),
        ]),
        Column::new("avatar").image().square(),
        Column::new("summary").format_using(|value, row| {
            json!(format!("{} ({})", value.as_str().unwrap_or(""), row["id"]))
        }),
        Column::new("secret").hidden(),
        Column::new("internal").visible(false),
        Column::new("slug")
            .link(
                |row| json!(format!("/p/{}", row["slug"].as_str().unwrap_or(""))),
                false,
                None,
            )
            .export_using(|value, _| json!(format!("slug:{}", value.as_str().unwrap_or("")))),
    ]
}

#[test]
fn column_options_serialize_like_php_and_validate() {
    let node = S::new()
        .table("posts")
        .columns(columns())
        .into_node()
        .to_value();
    let cols = node["options"]["columns"].as_array().expect("columns");
    let names: Vec<&str> = cols.iter().filter_map(|c| c["name"].as_str()).collect();
    assert!(!names.contains(&"secret") && !names.contains(&"internal"));
    assert_eq!(
        cols[0],
        json!({
            "name": "title", "label": "Title", "sortable": true, "searchable": true,
            "toggleable": true, "align": "left", "icon": { "name": "file", "position": "left" },
            "wrap": true, "tooltip": "The headline", "uppercase": true, "translatable": true
        })
    );
    let keys: Vec<&String> = cols[0].as_object().expect("object").keys().collect();
    assert_eq!(
        keys,
        [
            "name",
            "label",
            "sortable",
            "searchable",
            "toggleable",
            "align",
            "icon",
            "wrap",
            "tooltip",
            "uppercase",
            "translatable"
        ]
    );
    assert_eq!(
        cols[1],
        json!({ "name": "created_at", "kind": "date", "toggleable": true, "hiddenByDefault": true, "format": "d.m.Y" })
    );
    assert_eq!(
        cols[2],
        json!({ "name": "updated_at", "kind": "datetime", "wrap": false, "format": "d.m.Y H:i" })
    );
    assert_eq!(
        cols[3],
        json!({ "name": "views", "kind": "number", "align": "right", "decimals": 0 })
    );
    assert_eq!(
        cols[4]["boolean"],
        json!({ "trueIcon": "check", "falseIcon": "x", "trueColor": "success", "falseColor": "danger" })
    );
    assert_eq!(cols[5], json!({ "name": "flag", "kind": "boolean" }));
    assert_eq!(
        cols[6]["iconMap"],
        json!({ "ok": { "icon": "check", "color": "success" }, "bad": { "icon": "x" } })
    );
    assert_eq!(
        cols[7],
        json!({ "name": "avatar", "kind": "image", "shape": "square" })
    );
    assert_eq!(
        cols[9],
        json!({ "name": "slug", "kind": "link", "export": {} })
    );

    let errors: Vec<String> = validator()
        .iter_errors(&node)
        .map(|e| format!("{} at {}", e, e.instance_path))
        .collect();
    assert!(errors.is_empty(), "schema errors: {errors:#?}");
    tbtop_admin::wire::Node::round_trip(&node).unwrap_or_else(|e| panic!("typed model: {e}"));
}

#[test]
fn line_modes_are_exclusive_last_call_wins() {
    let wire = |c: Column| c.to_value();
    assert_eq!(
        wire(Column::new("a").wrap().no_wrap()),
        json!({ "name": "a", "noWrap": true })
    );
    assert_eq!(
        wire(Column::new("a").no_wrap().line_clamp(2)),
        json!({ "name": "a", "lineClamp": 2 })
    );
    assert_eq!(
        wire(Column::new("a").line_clamp(2).truncate()),
        json!({ "name": "a", "wrap": false })
    );
}

#[test]
fn visible_from_ships_the_breakpoint_and_is_absent_by_default() {
    let wire = |c: Column| c.to_value();
    assert_eq!(
        wire(Column::new("a").visible_from(Breakpoint::Md)),
        json!({ "name": "a", "visibleFrom": "md" })
    );
    assert_eq!(wire(Column::new("a")), json!({ "name": "a" }));
}

struct LeadsPage;

#[async_trait]
impl Page for LeadsPage {
    fn path(&self) -> &str {
        "leads"
    }

    fn title(&self) -> &str {
        "Leads"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let table = s
            .table("leads")
            .columns([
                Column::new("name").label("Name").searchable(),
                Column::new("created_at").label("Created").date("d.m.Y"),
                Column::new("status")
                    .label("Status")
                    .select_column()
                    .options([
                        FieldOption::new("new", "New"),
                        FieldOption::new("processed", "Processed"),
                    ])
                    .rules("required|in:new,processed"),
                Column::new("amount").label("Amount").money("USD"),
                Column::new("site").label("Site").link(
                    |row| json!(format!("https://{}", row["domain"].as_str().unwrap_or(""))),
                    true,
                    None,
                ),
                Column::new("note").label("Note").hidden(),
                Column::new("phone")
                    .label("Phone")
                    .visible(s.ctx.user.is_none()),
            ])
            .header_actions([s.export_action("leads")]);
        Ok(table.into_node())
    }
}

fn lead_rows() -> Vec<Map<String, Value>> {
    let row = |v: Value| v.as_object().cloned().expect("row");
    vec![
        row(
            json!({ "id": 1, "name": "Ann", "created_at": "2026-11-30 09:15:00", "status": "new",
                    "amount": 150000, "domain": "ann.example", "note": "vip", "phone": "123",
                    "password": "hash" }),
        ),
        row(
            json!({ "id": 2, "name": "Bob", "created_at": "2026-12-01", "status": "processed",
                    "amount": null, "domain": "bob.example", "note": "", "phone": "456",
                    "password": "hash" }),
        ),
    ]
}

fn leads_app() -> (laravel::Application, Arc<InMemoryDriver>) {
    let driver = Arc::new(InMemoryDriver::new().with_table("leads", lead_rows()));
    let admin = TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin"))
        .driver(driver.clone())
        .page(LeadsPage);
    (support::app([admin]), driver)
}

#[tokio::test]
async fn table_rows_are_projected_and_formatted() {
    let (app, _) = leads_app();
    let user = User::new(1, "Admin", "admin@example.com");
    let res = app.get("/admin/leads/tables/leads").acting_as(&user).await;
    res.assert_ok();
    let rows = res.json()["data"]["data"].clone();
    assert_eq!(
        rows[0],
        json!({ "id": 1, "_key": 1, "name": "Ann", "created_at": "30.11.2026", "status": "new",
                "amount": "1,500.00 USD", "site": "https://ann.example" })
    );
    assert_eq!(rows[1]["created_at"], json!("01.12.2026"));
    assert_eq!(rows[1]["amount"], Value::Null);
    // Column-level `searchable()` joins the table-wide search.
    let found = app
        .get("/admin/leads/tables/leads?search=bob")
        .acting_as(&user)
        .await;
    assert_eq!(found.json()["data"]["total"], json!(1));
}

#[tokio::test]
async fn hidden_columns_cannot_be_edited_and_select_values_are_checked() {
    let (app, driver) = leads_app();
    let user = User::new(1, "Admin", "admin@example.com");
    app.post("/admin/leads/cells/leads/note")
        .acting_as(&user)
        .json(json!({ "id": 1, "value": "x" }))
        .await
        .assert_status(404);
    app.post("/admin/leads/cells/leads/status")
        .acting_as(&user)
        .json(json!({ "id": 1, "value": "bogus" }))
        .await
        .assert_status(422);
    app.post("/admin/leads/cells/leads/status")
        .acting_as(&user)
        .json(json!({ "id": 1, "value": "processed" }))
        .await
        .assert_ok();
    assert_eq!(driver.all_rows("leads")[0]["status"], json!("processed"));
}

#[tokio::test]
async fn export_writes_the_cells_the_table_shows() {
    let (app, _) = leads_app();
    let user = User::new(1, "Admin", "admin@example.com");
    let res = app
        .get("/admin/leads/tables/leads/export/export?format=csv")
        .acting_as(&user)
        .await;
    res.assert_ok();
    let csv = res.text();
    let mut lines = csv.trim_start_matches('\u{feff}').lines();
    assert_eq!(lines.next(), Some("Name,Created,Status,Amount,Site"));
    assert_eq!(
        lines.next(),
        Some("Ann,30.11.2026,New,\"1,500.00 USD\",https://ann.example")
    );
    app.get("/admin/leads/tables/leads/export/export?format=csv&columns[]=note")
        .acting_as(&user)
        .await
        .assert_status(422);
}

#[cfg(feature = "database-sqlite")]
mod sql {
    use laravel::config::database::{ConnectionConfig, Database};
    use laravel::db::{DatabaseManager, Values};
    use tbtop_admin::server::SqlDriver;

    use super::*;

    /// The model names the table, key and columns; `password` is one of them.
    #[laravel::model::model(table = "users")]
    pub struct UserRow {
        pub id: i64,
        pub name: String,
        pub email: String,
        pub password: String,
    }

    struct UsersPage;

    #[async_trait]
    impl Page for UsersPage {
        fn path(&self) -> &str {
            "users"
        }

        fn title(&self) -> &str {
            "Users"
        }

        async fn structure(&self, s: &S) -> Result<Node, AdminError> {
            Ok(s.table_for::<UserRow>()
                .columns([
                    Column::new("name").label("Name"),
                    Column::new("email").label("Email").searchable(),
                ])
                .into_node())
        }
    }

    #[tokio::test]
    async fn a_password_column_never_reaches_the_browser() {
        let mut config = ConnectionConfig::new("sqlite::memory:");
        config.max_connections = 1;
        let connection = DatabaseManager::new(&Database::default(), ".")
            .connect(config)
            .expect("sqlite connection");
        connection
            .query(
                "create table users (id integer primary key, name text, email text, password text)",
            )
            .statement()
            .await
            .expect("create users");
        connection
            .table("users")
            .insert(
                Values::new()
                    .set("id", 1)
                    .set("name", "Ann")
                    .set("email", "ann@example.com")
                    .set("password", "$2y$hash"),
            )
            .await
            .expect("seed users");
        let admin = TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin"))
            .driver(Arc::new(SqlDriver::on(connection)))
            .page(UsersPage);
        let app = support::app([admin]);
        let user = User::new(1, "Admin", "admin@example.com");
        let res = app
            .get("/admin/users/tables/users?search=ann")
            .acting_as(&user)
            .await;
        res.assert_ok();
        assert_eq!(
            res.json()["data"]["data"],
            json!([{ "id": 1, "_key": 1, "name": "Ann", "email": "ann@example.com" }])
        );
        assert!(!res.text().contains("$2y$hash"));
    }
}

struct SplitPage;

#[async_trait]
impl Page for SplitPage {
    fn path(&self) -> &str {
        "split"
    }

    fn title(&self) -> &str {
        "Split"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let own = InMemoryDriver::new().with_table(
            "pages",
            vec![
                json!({ "id": 9, "title": "From the table's driver" })
                    .as_object()
                    .cloned()
                    .expect("row"),
            ],
        );
        Ok(s.stack((
            s.table("pages")
                .driver(Arc::new(own))
                .columns([Column::new("title").text_input()]),
            s.table("leads").columns([Column::new("name")]),
        ))
        .into_node())
    }
}

#[tokio::test]
async fn a_table_can_bring_its_own_driver() {
    let panel = Arc::new(InMemoryDriver::new().with_table("leads", lead_rows()));
    let admin = TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin"))
        .driver(panel)
        .page(SplitPage);
    let app = support::app([admin]);
    let user = User::new(1, "Admin", "admin@example.com");
    let own = app.get("/admin/split/tables/pages").acting_as(&user).await;
    assert_eq!(
        own.json()["data"]["data"][0]["title"],
        json!("From the table's driver")
    );
    let panel = app.get("/admin/split/tables/leads").acting_as(&user).await;
    assert_eq!(panel.json()["data"]["total"], json!(2));
    // The page's structure rebuilds per request, so its own in-memory driver is fresh: the
    // edit only has to reach it, not the panel's driver (which has no `pages`).
    app.post("/admin/split/cells/pages/title")
        .acting_as(&user)
        .json(json!({ "id": 9, "value": "Edited" }))
        .await
        .assert_ok();
}
