use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use tbtop_admin::{
    AdminRequest, AuthUser, Column, DisabledRange, Effects, FIELD_KINDS, FieldBuilder, FieldOption,
    FormChild, InMemoryDriver, InMemoryNotificationStore, IntoNode, Node, Notification, Page,
    PanelConfig, Rule, S, Summary, Tab, TabletopAdmin,
};

fn contracts_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("packages dir")
        .join("contracts")
}

fn load_validator() -> jsonschema::Validator {
    let schema_path = contracts_dir().join("structure.schema.json");
    let schema_str = std::fs::read_to_string(&schema_path).expect("read structure.schema.json");
    let schema: Value = serde_json::from_str(&schema_str).expect("parse schema");
    jsonschema::validator_for(&schema).expect("compile schema")
}

#[test]
fn all_26_field_kinds_validate_against_structure_schema() {
    let validator = load_validator();
    let s = S::new();

    let all_fields: Vec<FieldBuilder> = vec![
        s.text("f_text")
            .label("Text")
            .required()
            .rule(Rule::Max(100.0)),
        s.textarea("f_textarea").label("Textarea"),
        s.password("f_password")
            .label("Password")
            .rule(Rule::Min(8.0)),
        s.otp("f_otp").length(6).rule(Rule::Digits(6)),
        s.number("f_number").min(0).max(100).step(1),
        s.date("f_date"),
        s.datetime("f_datetime"),
        s.time("f_time").minute_step(15),
        s.daterange("f_daterange"),
        s.boolean("f_boolean"),
        s.checkbox("f_checkbox"),
        s.checkboxlist("f_checkboxlist")
            .options([FieldOption::new("a", "A")]),
        s.radio("f_radio").options([FieldOption::new("a", "A")]),
        s.togglebuttons("f_togglebuttons")
            .options([FieldOption::new("a", "A")]),
        s.slider("f_slider").min(0).max(10).step(1),
        s.select("f_select").options([FieldOption::new("a", "A")]),
        s.tags("f_tags"),
        s.colorpicker("f_colorpicker"),
        s.keyvalue("f_keyvalue"),
        s.slug("f_slug").from_field("f_text"),
        s.upload("f_upload").disk("public").directory("uploads"),
        s.media("f_media"),
        s.relation("f_relation").label_key("name"),
        s.repeater("f_repeater").fields([s.text("item").required()]),
        s.richtext("f_richtext"),
        s.in_filter("f_in").options([FieldOption::new("a", "A")]),
    ];

    assert_eq!(all_fields.len(), FIELD_KINDS.len());
    for (field, expected_kind) in all_fields.iter().zip(FIELD_KINDS.iter()) {
        assert_eq!(field.kind, *expected_kind);
    }

    let form = s.form(
        "allFields",
        all_fields.into_iter().map(FormChild::Field).collect(),
    );
    let tree = form.into_node().to_value();

    let errors: Vec<String> = validator
        .iter_errors(&tree)
        .map(|e| format!("{} -> {}", e.instance_path, e))
        .collect();
    assert!(
        errors.is_empty(),
        "All-26-fields schema errors:\n{}",
        errors.join("\n")
    );
}

struct TestPostsPage {
    driver: Arc<InMemoryDriver>,
}

impl Page for TestPostsPage {
    fn path(&self) -> &str {
        "posts"
    }

    fn title(&self) -> &str {
        "Posts"
    }

    fn structure(&self, s: &S) -> Node {
        let driver_create = Arc::clone(&self.driver);
        let driver_delete = Arc::clone(&self.driver);

        let form = s
            .form(
                "postForm",
                vec![
                    FormChild::Field(
                        s.text("title")
                            .label("Title")
                            .required()
                            .rules([Rule::Min(3.0), Rule::Max(100.0)]),
                    ),
                    FormChild::Field(
                        s.slug("slug")
                            .from_field("title")
                            .required()
                            .rule(Rule::Regex("/^[a-z0-9-]+$/".into())),
                    ),
                    FormChild::Field(
                        s.select("category")
                            .query(|search, _| {
                                let all = vec![
                                    FieldOption::new("rust", "Rust"),
                                    FieldOption::new("php", "PHP"),
                                ];
                                all.into_iter()
                                    .filter(|o| {
                                        search.is_empty()
                                            || o.label
                                                .to_lowercase()
                                                .contains(&search.to_lowercase())
                                    })
                                    .collect()
                            })
                            .creatable(
                                [s.text("name").required()],
                                |v| json!({ "value": v["name"], "label": v["name"] }),
                            ),
                    ),
                    FormChild::Field(s.daterange("window").disabled_ranges(|deps| {
                        let start = if deps.get("title").and_then(Value::as_str) == Some("VIP") {
                            "2026-12-01"
                        } else {
                            "2026-11-01"
                        };
                        vec![DisabledRange::new(Some(start), None)]
                    })),
                    FormChild::Field(
                        s.repeater("sections")
                            .rules([Rule::Array])
                            .fields([s.text("heading").required()]),
                    ),
                    FormChild::LiveRegion(s.live_region("preview").depends_on(["title"]).render(
                        |deps| {
                            let t = deps.get("title").and_then(Value::as_str).unwrap_or("Empty");
                            vec![S::new().display_text(format!("Live: {t}")).into_node()]
                        },
                    )),
                ],
            )
            .on_submit(move |ctx| {
                let mut row = ctx.data.clone();
                row.insert("id".into(), json!(99));
                driver_create.insert_row("posts", row);
                Effects::make()
                    .notify("Saved")
                    .refresh_table(Some("posts".into()))
            });
        let form = s.register_form(form);

        let stat = s.register_stat(s.stat("Count").value_fn(|params| {
            let mult = params
                .get("mult")
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(1);
            json!(10 * mult)
        }));

        let mut chart_opts = Map::new();
        chart_opts.insert("xKey".into(), json!("day"));
        let chart = s.register_chart(
            s.chart("traffic", "bar", chart_opts)
                .query(|_| json!([{ "day": "Mon", "hits": 5 }])),
        );

        let table = s
            .table("posts")
            .columns([
                Column::make("title")
                    .label("Title")
                    .kind("text")
                    .sortable()
                    .individually_searchable(),
                Column::make("status")
                    .label("Status")
                    .select_column()
                    .options([
                        FieldOption::new("draft", "Draft"),
                        FieldOption::new("published", "Published"),
                    ])
                    .rules([
                        Rule::Required,
                        Rule::In(vec!["draft".into(), "published".into()]),
                    ])
                    .on_save(|_, _| Some(Effects::make().notify("Updated"))),
                Column::make("views")
                    .label("Views")
                    .number()
                    .sortable()
                    .summarize([Summary::sum(Some("Total".into())), Summary::count(None)]),
            ])
            .searchable(["title"])
            .filters([s.in_filter("status").options([
                FieldOption::new("draft", "Draft"),
                FieldOption::new("published", "Published"),
            ])])
            .default_sort("views", "desc")
            .reorderable("sort_order")
            .tabs([
                Tab::make("all").label("All").count(),
                Tab::make("published")
                    .label("Published")
                    .where_eq("status", "published")
                    .count(),
            ])
            .row_actions([
                s.action("delete")
                    .label("Delete")
                    .authorize("posts.delete")
                    .handle(
                        move |ctx| {
                            if let Some(id) = ctx.row.as_ref().and_then(|r| r.get("id")).cloned() {
                                driver_delete.delete_ids("posts", &[id]);
                            }
                            Effects::make().refresh_table(Some("posts".into()))
                        },
                        ["row"],
                    ),
                s.action("inspect")
                    .label("Inspect")
                    .modal("Inspect", None, None)
                    .query(|ctx| json!({ "row": ctx.row }), ["row"]),
            ]);
        let table = s.register_table(table);

        s.stack([
            stat.into_node(),
            chart.into_node(),
            table.into_node(),
            form.into_node(),
        ])
    }
}

fn make_admin() -> (TabletopAdmin, Arc<InMemoryDriver>) {
    let rows: Vec<Map<String, Value>> = vec![
        json!({ "id": 1, "title": "Alpha post", "status": "published", "views": 300, "sort_order": 1 })
            .as_object()
            .unwrap()
            .clone(),
        json!({ "id": 2, "title": "Beta draft", "status": "draft", "views": 50, "sort_order": 2 })
            .as_object()
            .unwrap()
            .clone(),
        json!({ "id": 3, "title": "Gamma post", "status": "published", "views": 150, "sort_order": 3 })
            .as_object()
            .unwrap()
            .clone(),
    ];
    let driver = Arc::new(InMemoryDriver::new().with_table("posts", rows));
    let notifications = Arc::new(InMemoryNotificationStore::new());
    notifications.push(Notification {
        id: "n1".into(),
        title: "Hello".into(),
        body: None,
        level: "info".into(),
        read: false,
        created_at: "2026-12-01T00:00:00Z".into(),
    });

    let config = PanelConfig::new("admin", "/admin")
        .brand_name("Test Admin")
        .locales(["en", "uk"])
        .require_auth("/login");

    let admin = TabletopAdmin::new(config)
        .driver(driver.clone())
        .notifications(notifications)
        .configure_abilities(|ctx| {
            ctx.define_ability("posts.delete", |user, _| {
                user.map(|u| u.email == "admin@example.com")
                    .unwrap_or(false)
            });
        })
        .page(TestPostsPage {
            driver: driver.clone(),
        });

    (admin, driver)
}

#[tokio::test]
async fn end_to_end_admin_contract_endpoints() {
    let (admin, driver) = make_admin();
    let admin_user = AuthUser::new("1", "Admin", "admin@example.com");
    let viewer_user = AuthUser::new("2", "Viewer", "viewer@example.com");

    // 1. Guest redirects to login when require_auth is enabled
    let res = admin.handle(AdminRequest::get("/admin/posts")).await;
    assert_eq!(res.status, 302);
    assert_eq!(
        res.headers.get("location").map(String::as_str),
        Some("/login")
    );

    // 2. Inertia GET returns valid StructureNode page object
    let res = admin
        .handle(
            AdminRequest::get("/admin/posts")
                .with_header("X-Inertia", "true")
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(res.status, 200);
    assert_eq!(
        res.headers.get("x-inertia").map(String::as_str),
        Some("true")
    );
    let payload = res.as_json().unwrap();
    assert_eq!(payload["component"], "tbtop/AdminPage");
    let validator = load_validator();
    assert!(validator.is_valid(&payload["props"]["structure"]));

    // 3. Form validation enforces Rust-typed per-field rules + wildcard repeater rules (422)
    let bad_form = admin
        .handle(
            AdminRequest::post(
                "/admin/posts/form/postForm",
                json!({
                    "title": "Hi",
                    "slug": "INVALID SLUG!",
                    "sections": [{ "heading": "" }]
                }),
            )
            .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(bad_form.status, 422);
    let errs = &bad_form.as_json().unwrap()["errors"];
    assert!(errs.get("title").is_some());
    assert!(errs.get("slug").is_some());
    assert!(errs.get("sections.0.heading").is_some());

    // 4. Valid form submission runs handler and returns effects
    let ok_form = admin
        .handle(
            AdminRequest::post(
                "/admin/posts/form/postForm",
                json!({
                    "title": "Valid Title",
                    "slug": "valid-title",
                    "sections": [{ "heading": "Intro" }]
                }),
            )
            .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(ok_form.status, 200);
    assert_eq!(ok_form.as_json().unwrap()["effects"][0]["kind"], "notify");
    assert_eq!(driver.all_rows("posts").len(), 4);

    // 5. Table query: default sort, filter, tab, summaries, tabCounts
    let tbl = admin
        .handle(
            AdminRequest::get("/admin/posts/table/posts")
                .with_query("tab", "published")
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(tbl.status, 200);
    let tbl_json = tbl.as_json().unwrap();
    assert_eq!(tbl_json["total"], 2);
    assert_eq!(tbl_json["rows"][0]["title"], "Alpha post");
    assert_eq!(tbl_json["summaries"]["views"][0]["value"], 450);
    assert_eq!(tbl_json["tabCounts"]["published"], 2);

    // 6. Inline edit validates column rules (422 on bad option, 200 on valid)
    let bad_inline = admin
        .handle(
            AdminRequest::patch(
                "/admin/posts/table/posts/inline",
                json!({ "id": 2, "column": "status", "value": "bogus" }),
            )
            .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(bad_inline.status, 422);

    let ok_inline = admin
        .handle(
            AdminRequest::patch(
                "/admin/posts/table/posts/inline",
                json!({ "id": 2, "column": "status", "value": "published" }),
            )
            .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(ok_inline.status, 200);
    assert_eq!(ok_inline.as_json().unwrap()["ok"], true);

    // 7. Reorder + CSV export
    let reorder = admin
        .handle(
            AdminRequest::post(
                "/admin/posts/table/posts/reorder",
                json!({ "ids": [3, 2, 1] }),
            )
            .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(reorder.status, 200);

    let csv_res = admin
        .handle(AdminRequest::get("/admin/posts/table/posts/export").with_user(admin_user.clone()))
        .await;
    assert_eq!(csv_res.status, 200);
    assert!(
        csv_res
            .as_text()
            .unwrap()
            .starts_with("Title,Status,Views\n")
    );

    // 8. Action authorization (403 for viewer, 200 for admin) & modal query
    let forbidden = admin
        .handle(
            AdminRequest::post("/admin/posts/action/delete", json!({ "row": { "id": 99 } }))
                .with_user(viewer_user),
        )
        .await;
    assert_eq!(forbidden.status, 403);

    let allowed = admin
        .handle(
            AdminRequest::post("/admin/posts/action/delete", json!({ "row": { "id": 99 } }))
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(allowed.status, 200);

    let modal_q = admin
        .handle(
            AdminRequest::post(
                "/admin/posts/modal/inspect/query",
                json!({ "row": { "id": 1 } }),
            )
            .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(modal_q.status, 200);
    assert_eq!(modal_q.as_json().unwrap()["data"]["row"]["id"], 1);

    // 9. Async select options, creatable mini-form, disabled ranges, live region, stat, chart, upload
    let opts = admin
        .handle(
            AdminRequest::get("/admin/posts/field/category/options")
                .with_query("search", "ru")
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(
        opts.as_json().unwrap()["options"].as_array().unwrap().len(),
        1
    );

    let created = admin
        .handle(
            AdminRequest::post(
                "/admin/posts/field/category/create",
                json!({ "name": "Go" }),
            )
            .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(created.status, 200);
    assert_eq!(created.as_json().unwrap()["option"]["value"], "Go");

    let ranges = admin
        .handle(
            AdminRequest::post(
                "/admin/posts/field/window/disabled-ranges",
                json!({ "title": "VIP" }),
            )
            .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(ranges.as_json().unwrap()["ranges"][0]["from"], "2026-12-01");

    let live = admin
        .handle(
            AdminRequest::post(
                "/admin/posts/live-region/preview",
                json!({ "title": "Rust" }),
            )
            .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(
        live.as_json().unwrap()["nodes"][0]["options"]["content"],
        "Live: Rust"
    );

    let stat = admin
        .handle(
            AdminRequest::get("/admin/posts/stat/Count")
                .with_query("mult", "3")
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(stat.as_json().unwrap()["value"], 30);

    let chart = admin
        .handle(AdminRequest::get("/admin/posts/chart/traffic").with_user(admin_user.clone()))
        .await;
    assert_eq!(chart.as_json().unwrap()["data"][0]["hits"], 5);

    let upload = admin
        .handle(
            AdminRequest::post(
                "/admin/posts/upload/avatar",
                json!({ "name": "logo.txt", "content": "hello" }),
            )
            .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(upload.status, 200);
    assert_eq!(upload.as_json().unwrap()["path"], "avatar/logo.txt");

    // 10. Panel endpoints: notifications & locale
    let notifs = admin
        .handle(AdminRequest::get("/admin/_tbtop/notifications").with_user(admin_user.clone()))
        .await;
    assert_eq!(notifs.as_json().unwrap()["unread"], 1);

    let mark = admin
        .handle(
            AdminRequest::post("/admin/_tbtop/notifications/read", json!({ "id": "n1" }))
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(mark.status, 200);

    let notifs_after = admin
        .handle(AdminRequest::get("/admin/_tbtop/notifications").with_user(admin_user.clone()))
        .await;
    assert_eq!(notifs_after.as_json().unwrap()["unread"], 0);

    let locale_ok = admin
        .handle(
            AdminRequest::post("/admin/_tbtop/locale", json!({ "locale": "uk" }))
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(locale_ok.status, 200);
    assert_eq!(locale_ok.as_json().unwrap()["locale"], "uk");
}
