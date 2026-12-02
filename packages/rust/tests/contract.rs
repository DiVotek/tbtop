use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tbtop_admin::{
    AdminError, AdminRequest, AuthUser, Chrome, Color, Column, DisabledRange, Effects,
    EmailVerificationPage, ExportAction, FIELD_KINDS, FieldBuilder, FieldOption, Flash,
    ForgotPasswordPage, InMemoryDriver, InMemoryNotificationStore, IntoNode, LoginPage, MaxWidth,
    ModalSize, Node, Notification, Page, PanelConfig, PanelRegistry, ProfilePage,
    ResetPasswordPage, Rule, S, SectionOpts, SortDir, StylePreset, Summary, Tab, TabletopAdmin,
    TwoFactorChallengePage, UploadedPart, UrlSigner, UserMenuItem, ValidationFailure, async_trait,
    fields, validate, validate_with_driver,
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

    let all_fields: Vec<FieldBuilder> = fields![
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

    let form = s.form("allFields", all_fields);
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

#[async_trait]
impl Page for TestPostsPage {
    fn path(&self) -> &str {
        "posts"
    }

    fn title(&self) -> &str {
        "Posts"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let driver_create = Arc::clone(&self.driver);
        let driver_delete = Arc::clone(&self.driver);

        let form = s
            .form(
                "postForm",
                (
                    s.upload("avatar").directory("avatars"),
                    s.text("title")
                        .label("Title")
                        .required()
                        .rules([Rule::Min(3.0), Rule::Max(100.0)]),
                    s.slug("slug")
                        .from_field("title")
                        .required()
                        .rule(Rule::regex("/^[a-z0-9-]+$/")),
                    s.select("category")
                        .query(|search, _| {
                            let all = vec![
                                FieldOption::new("rust", "Rust"),
                                FieldOption::new("php", "PHP"),
                            ];
                            all.into_iter()
                                .filter(|o| {
                                    search.is_empty()
                                        || o.label.to_lowercase().contains(&search.to_lowercase())
                                })
                                .collect()
                        })
                        .creatable(
                            [s.text("name").required()],
                            |v| json!({ "value": v["name"], "label": v["name"] }),
                        ),
                    s.daterange("window").disabled_ranges(|deps| {
                        let start = if deps.get("title").and_then(Value::as_str) == Some("VIP") {
                            "2026-12-01"
                        } else {
                            "2026-11-01"
                        };
                        vec![DisabledRange::new(Some(start), None)]
                    }),
                    s.repeater("sections")
                        .rules([Rule::Array])
                        .fields([s.text("heading").required()]),
                    s.live_region("preview")
                        .depends_on(["title"])
                        .render(|deps| {
                            let t = deps.get("title").and_then(Value::as_str).unwrap_or("Empty");
                            S::new().display_text(format!("Live: {t}"))
                        }),
                ),
            )
            .on_submit(move |ctx| {
                let mut row = ctx.data.clone();
                row.insert("id".into(), json!(99));
                driver_create.insert_row("posts", row);
                Effects::make().notify("Saved").refresh_table("posts")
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
                    .summarize([Summary::sum().label("Total"), Summary::count()]),
            ])
            .searchable(["title"])
            .filters([s.in_filter("status").options([
                FieldOption::new("draft", "Draft"),
                FieldOption::new("published", "Published"),
            ])])
            .default_sort("views", "desc")
            .reorderable("sort_order")
            .header_actions([ExportAction::make("posts")])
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
                            Effects::make().refresh_table("posts")
                        },
                        ["row"],
                    ),
                s.action("inspect")
                    .label("Inspect")
                    .modal("Inspect", None, None)
                    .query(|ctx| json!({ "row": ctx.row }), ["row"]),
            ]);
        let table = s.register_table(table);

        Ok(s.stack((stat, chart, table, form)))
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
    notifications.push(Notification::new("n1", "Hello").color("info"));

    let config = PanelConfig::new("admin", "/admin")
        .brand_name("Test Admin")
        .locales(["en", "uk"])
        .require_auth("/login");

    let admin = TabletopAdmin::in_memory(config)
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
    assert_eq!(payload["component"], "admin/page");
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
                    "title": "  Valid Title  ",
                    "slug": "valid-title",
                    "sections": [{ "heading": "Intro" }],
                    "is_admin": true
                }),
            )
            .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(ok_form.status, 200);
    assert_eq!(ok_form.as_json().unwrap()["effects"][0]["kind"], "notify");
    assert_eq!(driver.all_rows("posts").len(), 4);
    // The handler sees the validated data: trimmed, undeclared keys dropped.
    let saved = driver.all_rows("posts").pop().unwrap();
    assert_eq!(saved["title"], "Valid Title");
    assert!(!saved.contains_key("is_admin"));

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
    assert!(ok_inline.as_json().unwrap()["effects"].is_array());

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
        .handle(
            AdminRequest::get("/admin/posts/tables/posts/export/export")
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(csv_res.status, 200);
    assert_eq!(
        csv_res
            .headers
            .get("content-disposition")
            .map(String::as_str),
        Some("attachment; filename=\"posts.csv\"")
    );
    assert!(
        csv_res
            .as_bytes()
            .unwrap()
            .starts_with("\u{FEFF}Title,Status,Views\r\n".as_bytes())
    );
    let unknown_export = admin
        .handle(
            AdminRequest::get("/admin/posts/tables/posts/export/delete")
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(unknown_export.status, 404);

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
    assert_eq!(created.as_json().unwrap()["value"], "Go");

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
            AdminRequest::post_file(
                "/admin/posts/uploads/avatar",
                UploadedPart {
                    filename: "../../logo.txt".into(),
                    content_type: "text/plain".into(),
                    bytes: b"hello".to_vec(),
                },
                json!({}),
            )
            .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(upload.status, 200);
    let stored = &upload.as_json().unwrap()["data"];
    let stored_path = stored["path"].as_str().unwrap();
    assert!(stored_path.starts_with("avatars/") && stored_path.ends_with(".txt"));
    assert!(!stored_path.contains(".."));
    assert_eq!(stored["url"], format!("/storage/{stored_path}"));

    // 10. Panel endpoints: notifications & locale
    let notifs = admin
        .handle(AdminRequest::get("/admin/api/notifications").with_user(admin_user.clone()))
        .await;
    let notifs_json = notifs.as_json().unwrap();
    assert_eq!(notifs_json["unreadCount"], 1);
    let keys: Vec<&String> = notifs_json.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["data", "unreadCount"]);

    let mark = admin
        .handle(
            AdminRequest::post("/admin/api/notifications/n1/read", json!({}))
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(mark.status, 204);

    let notifs_after = admin
        .handle(AdminRequest::get("/admin/api/notifications").with_user(admin_user.clone()))
        .await;
    assert_eq!(notifs_after.as_json().unwrap()["unreadCount"], 0);

    let guest_notifs = admin
        .handle(
            AdminRequest::get("/admin/api/notifications").with_header("Accept", "application/json"),
        )
        .await;
    assert_eq!(guest_notifs.status, 401);

    let locale_ok = admin
        .handle(
            AdminRequest::post("/admin/locale", json!({ "locale": "uk" }))
                .with_header("Referer", "/admin/posts")
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(locale_ok.status, 302);
    assert_eq!(locale_ok.locale.as_deref(), Some("uk"));
    assert_eq!(
        locale_ok.headers.get("location").map(String::as_str),
        Some("/admin/posts")
    );

    // Unknown URL under the prefix renders the panel's `admin/error` page (404).
    let missing = admin
        .handle(
            AdminRequest::get("/admin/nope")
                .with_header("X-Inertia", "true")
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(missing.status, 404);
    let missing_json = missing.as_json().unwrap();
    assert_eq!(missing_json["component"], "admin/error");
    assert_eq!(missing_json["props"]["status"], 404);
    assert_eq!(missing_json["props"]["tbtop"]["panel"], "admin");
}

struct CustomChrome;
impl Chrome for CustomChrome {
    fn footer(&self, s: &S) -> Option<Node> {
        Some(
            s.display_text("Powered by Tabletop Rust")
                .variant("muted")
                .into_node(),
        )
    }
}

struct BadChrome;
impl Chrome for BadChrome {
    fn header(&self, s: &S) -> Option<Node> {
        Some(
            s.action("boom")
                .handle(|_| Effects::make(), Vec::<String>::new())
                .into_node(),
        )
    }
}

#[tokio::test]
async fn extended_contracts_table_chrome_multipanel_xlsx_media_and_auth() {
    let schema = load_validator();
    let s = S::new();

    // 1. Column::width, Column::copyable, TableBuilder::row_click, DisplayValueBlock::copyable
    let table_node = s
        .table("items")
        .columns([
            Column::make("code")
                .label("Code")
                .width("120px")
                .copyable(Some("Code copied".into())),
            Column::make("title").label("Title"),
        ])
        .row_click("edit")
        .into_node()
        .to_value();
    assert_eq!(table_node["options"]["rowClick"], "edit");
    assert_eq!(table_node["options"]["columns"][0]["width"], "120px");
    assert_eq!(
        table_node["options"]["columns"][0]["copyable"]["message"],
        "Code copied"
    );
    assert_eq!(
        table_node["options"]["columns"][0]["copyable"]["duration"],
        2000
    );
    assert!(
        schema.validate(&table_node).is_ok(),
        "table with rowClick/width/copyable must pass schema"
    );

    let dv = s
        .display_value("abc-123")
        .label("API Key")
        .copyable(Some("Key copied"))
        .into_node()
        .to_value();
    assert_eq!(dv["options"]["copyable"]["message"], "Key copied");
    assert_eq!(dv["options"]["copyable"]["duration"], 2000);
    assert!(schema.validate(&dv).is_ok());

    // 2. Custom field registration & custom block
    S::register_field("rating", |name| {
        FieldBuilder::new("rating", name).label("Star Rating")
    });
    let rating = s.custom_field("rating", "score").into_node().to_value();
    assert_eq!(rating["kind"], "rating");
    assert_eq!(rating["options"]["label"], "Star Rating");

    let mut custom_opts = Map::new();
    custom_opts.insert("level".into(), json!(5));
    let custom_blk = s.custom_block("sparkline", custom_opts).to_value();
    assert_eq!(custom_blk["kind"], "sparkline");
    assert_eq!(custom_blk["options"]["level"], 5);

    // 3. Chrome-as-DSL + userMenuItems + Auth base pages + XLSX + MediaLibrary
    let (base_admin, driver) = make_admin();
    let _ = base_admin;

    let admin = TabletopAdmin::in_memory(
        PanelConfig::new("admin", "/admin")
            .brand_name("Contract Panel")
            .require_auth("/admin/login")
            .chrome(CustomChrome)
            .user_menu_items([UserMenuItem {
                label: "Profile".into(),
                href: "/admin/profile".into(),
                icon: Some("user".into()),
                new_tab: false,
            }]),
    )
    .driver(driver.clone())
    .page(TestPostsPage {
        driver: driver.clone(),
    })
    .page(
        LoginPage::new()
            .redirect_to("/admin/posts")
            .forgot_password_url("/admin/forgot-password"),
    )
    .page(ForgotPasswordPage::new(|_| Effects::make().notify("Sent")).login_url("/admin/login"))
    .page(ResetPasswordPage::new(|_| {
        Effects::make().redirect("/admin/login")
    }))
    .page(EmailVerificationPage::new(|_| {
        Effects::make().notify("Resent")
    }))
    .page(TwoFactorChallengePage::new(|_| {
        Effects::make().redirect("/admin/posts")
    }))
    .page(
        ProfilePage::new(|_| Effects::make().notify("Saved"))
            .on_update_password(|_| Effects::make().notify("Password updated")),
    );

    // Guest can reach public LoginPage even with require_auth enabled; layout == "auth"
    let login_res = admin
        .handle(AdminRequest::get("/admin/login").with_header("X-Inertia", "true"))
        .await;
    assert_eq!(login_res.status, 200);
    let login_json = login_res.as_json().unwrap();
    assert_eq!(login_json["props"]["layout"], "auth");
    assert!(schema.validate(&login_json["props"]["structure"]).is_ok());
    assert_eq!(
        login_json["props"]["tbtop"]["userMenuItems"][0]["label"],
        "Profile"
    );
    assert_eq!(
        login_json["props"]["tbtop"]["chrome"]["footer"]["options"]["content"],
        "Powered by Tabletop Rust"
    );

    // Login form validation fails on invalid email
    let bad_login = admin
        .handle(AdminRequest::post(
            "/admin/login/forms/login",
            json!({ "email": "not-an-email", "password": "secret" }),
        ))
        .await;
    assert_eq!(bad_login.status, 422);

    // Profile page requires auth & uses admin layout
    let admin_user = AuthUser::new("1", "Admin", "admin@example.com");
    let profile_res = admin
        .handle(
            AdminRequest::get("/admin/profile")
                .with_header("X-Inertia", "true")
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(profile_res.status, 200);
    assert_eq!(profile_res.as_json().unwrap()["props"]["layout"], "admin");
    assert!(
        schema
            .validate(&profile_res.as_json().unwrap()["props"]["structure"])
            .is_ok()
    );

    // 4. XLSX export returns valid OOXML ZIP
    let xlsx_res = admin
        .handle(
            AdminRequest::get("/admin/posts/tables/posts/export/export")
                .with_query("format", "xlsx")
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(xlsx_res.status, 200);
    assert_eq!(
        xlsx_res.headers.get("content-type").map(String::as_str),
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
    );
    let bytes = xlsx_res.as_bytes().expect("xlsx bytes");
    assert!(
        bytes.starts_with(b"PK\x03\x04"),
        "must be a valid ZIP header"
    );
    let as_lossy = String::from_utf8_lossy(bytes);
    assert!(as_lossy.contains("xl/worksheets/sheet1.xml"));

    // 5. MediaLibrary CRUD endpoints
    let folder_res = admin
        .handle(
            AdminRequest::post("/admin/api/media/folders", json!({ "name": "Banners" }))
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(folder_res.status, 201);
    let folder_id = folder_res.as_json().unwrap()["id"].as_i64().unwrap();

    let upload_res = admin
        .handle(
            AdminRequest::post_file(
                "/admin/api/media/upload",
                UploadedPart {
                    filename: "hero.png".into(),
                    content_type: "image/png".into(),
                    bytes: vec![0; 4096],
                },
                json!({ "folderId": folder_id.to_string() }),
            )
            .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(upload_res.status, 201);
    let media_id = upload_res.as_json().unwrap()["id"].as_i64().unwrap();

    let list_res = admin
        .handle(
            AdminRequest::get("/admin/api/media")
                .with_query("folder", folder_id.to_string())
                .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(list_res.status, 200);
    assert_eq!(list_res.as_json().unwrap()["total"], 1);
    assert_eq!(list_res.as_json().unwrap()["data"][0]["name"], "hero.png");

    let patch_res = admin
        .handle(
            AdminRequest::patch(
                format!("/admin/api/media/{media_id}"),
                json!({ "alt": "Hero banner", "tags": ["home"] }),
            )
            .with_user(admin_user.clone()),
        )
        .await;
    assert_eq!(patch_res.status, 200);
    assert_eq!(patch_res.as_json().unwrap()["alt"], "Hero banner");

    // 6. Multi-panel registry longest-prefix dispatch
    let app_panel = TabletopAdmin::new(PanelConfig::new("app", "/app"));
    let billing_panel = TabletopAdmin::new(PanelConfig::new("billing", "/app/billing"));
    let registry = PanelRegistry::new(vec![app_panel, billing_panel]);
    assert_eq!(
        registry
            .match_panel("/app/billing/invoices")
            .unwrap()
            .config
            .id,
        "billing"
    );
    assert_eq!(
        registry.match_panel("/app/dashboard").unwrap().config.id,
        "app"
    );
}

#[tokio::test]
#[should_panic(expected = "Chrome trees are page-independent")]
async fn chrome_rejects_server_actions() {
    let admin = TabletopAdmin::new(PanelConfig::new("admin", "/admin").chrome(BadChrome))
        .page(LoginPage::new());
    let _ = admin
        .handle(AdminRequest::get("/admin/login").with_header("X-Inertia", "true"))
        .await;
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct TypedPostPayload {
    title: String,
    publish_date: Option<String>,
}

struct ErgonomicsAndAuditPage {
    driver: Arc<InMemoryDriver>,
}

#[async_trait]
impl Page for ErgonomicsAndAuditPage {
    fn path(&self) -> &str {
        "audit"
    }

    fn title(&self) -> &str {
        "Audit"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let _ = &self.driver;

        // #1 Auto-registration + nested s.section inside s.form (NO s.register_* calls!)
        let form = s
            .form(
                "nestedForm",
                (
                    s.section(
                        SectionOpts::new().title("Nested section"),
                        (
                            s.text("title")
                                .label("Title")
                                .required()
                                .rules([Rule::min(3), Rule::regex(r"^[A-Za-z0-9 ]+$")]),
                            s.upload("contract")
                                .directory("contracts")
                                .visibility("private"),
                            s.select("author")
                                .label("Author")
                                .searchable()
                                .query_async(|search, _deps| async move {
                                    let all = vec![
                                        FieldOption::new("1", "Alice"),
                                        FieldOption::new("2", "Bob"),
                                    ];
                                    all.into_iter()
                                        .filter(|o| {
                                            o.label.to_lowercase().contains(&search.to_lowercase())
                                        })
                                        .collect()
                                })
                                .on_load(|vals, _| {
                                    vals.iter()
                                        .filter_map(|v| v.as_str())
                                        .map(|id| match id {
                                            "1" => FieldOption::new("1", "Alice"),
                                            "2" => FieldOption::new("2", "Bob"),
                                            other => FieldOption::new(other, other),
                                        })
                                        .collect()
                                }),
                            s.live_region("viewsPreview")
                                .depends_on(["views"])
                                .render(|deps| {
                                    S::new().display_text(format!(
                                        "Views: {}",
                                        deps.get("views").unwrap_or(&Value::Null)
                                    ))
                                }),
                        ),
                    ),
                    s.actions_row([
                        s.action("save")
                            .label("Save")
                            .color(Color::Primary)
                            .submit(),
                        s.action("skipVal")
                            .label("Draft")
                            .without_validation()
                            .on_form(|_| Effects::make().notify("Saved draft")),
                    ]),
                ),
            )
            .record(json!({ "title": "Init", "views": 42 }))
            .on_submit_async(|ctx| async move {
                let typed: TypedPostPayload = ctx.data_as()?;
                Ok(Effects::make()
                    .notify(format!("Saved {}", typed.title))
                    .redirect("/admin/audit"))
            });

        let table = s
            .table("posts")
            .columns([
                Column::make("title")
                    .label("Title")
                    .export(Some("Title"), true)
                    .text_input()
                    .on_save(|_, _| Some(Effects::make().refresh_table("posts"))),
                Column::make("status").label("Status"),
                Column::make("views").label("Views").number(),
            ])
            .default_sort("views", SortDir::Desc)
            .filters([s.select("status").query(|search, _| {
                vec![
                    FieldOption::new("published", "Published"),
                    FieldOption::new("draft", "Draft"),
                ]
                .into_iter()
                .filter(|o| o.label.to_lowercase().contains(&search.to_lowercase()))
                .collect()
            })])
            .row_actions([
                s.action("touchRow").label("Touch").on_row(|ctx| {
                    let id = ctx
                        .row
                        .as_ref()
                        .and_then(|r| r.get("id"))
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    Effects::make().notify(format!("Touched {id}"))
                }),
                s.action("previewModal")
                    .label("Preview")
                    .modal("Preview", None, None)
                    .modal_width(ModalSize::Lg),
                s.action("secretDelete")
                    .label("Secret Delete")
                    .authorize("posts.delete")
                    .on_row(|_| Effects::make()),
            ]);

        let chart = s
            .line_chart("viewsByMonth")
            .x_key("month")
            .series("views", "Views")
            .query_async(|_| async move { json!([{ "month": "Jan", "views": 100 }]) });

        Ok(s.stack((s.heading("Audit"), form, table, chart)))
    }
}

#[tokio::test]
async fn p0_p1_and_rust_ergonomics_contract_tests() {
    let schema = load_validator();
    let (_, driver) = make_admin();
    let logged_out = Arc::new(AtomicBool::new(false));
    let logged_out_flag = Arc::clone(&logged_out);
    let notifications = Arc::new(InMemoryNotificationStore::new());
    notifications.push(
        Notification::new("n1", "Alert")
            .body("Details")
            .color("info"),
    );

    let admin = TabletopAdmin::in_memory(
        PanelConfig::new("admin", "/admin")
            .brand_name("Audit")
            .style_preset(StylePreset::Vega)
            .max_content_width(MaxWidth::Xl7),
    )
    .driver(driver.clone())
    .notifications(notifications)
    .configure_abilities(|ctx| {
        ctx.define_ability("posts.delete", |user, _| {
            user.map(|u| u.email == "admin@example.com")
                .unwrap_or(false)
        });
    })
    .on_logout(move |_| {
        logged_out_flag.store(true, Ordering::SeqCst);
    })
    .page(ErgonomicsAndAuditPage {
        driver: driver.clone(),
    })
    .page(ResetPasswordPage::new(|_| Effects::make().notify("Reset")));

    let viewer = AuthUser::new("2", "Viewer", "viewer@example.com");

    // 1. Page renders cleanly, passes structure.schema.json (P1 #1 export on:true omitted, P1 #2 validate:false, P1 #3 stringified initialDeps, P1 #6 unauthorized table row_action filtered out!)
    let page_res = admin
        .handle(
            AdminRequest::get("/admin/audit")
                .with_header("X-Inertia", "true")
                .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(page_res.status, 200);
    let structure = &page_res.as_json().unwrap()["props"]["structure"];
    let errs: Vec<String> = schema
        .iter_errors(structure)
        .map(|e| format!("{} -> {}", e.instance_path, e))
        .collect();
    assert!(errs.is_empty(), "Schema errors:\n{}", errs.join("\n"));

    let structure_str = serde_json::to_string(structure).unwrap();
    assert!(
        !structure_str.contains("secretDelete"),
        "P1 #6: unauthorized table row action must be filtered out"
    );
    assert!(
        structure_str.contains("\"validate\":false"),
        "P1 #2: without_validation() must emit validate:false"
    );

    // 2. Auto-registration + nested form validation works (P1 #5 Inertia 303 + flashed errors & effects)
    let bad_nested = admin
        .handle(
            AdminRequest::post(
                "/admin/audit/forms/nestedForm",
                json!({ "title": "  ab  " }),
            )
            .with_header("X-Inertia", "true")
            .with_header("Referer", "/admin/audit")
            .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(bad_nested.status, 303);
    assert!(
        bad_nested
            .flash
            .as_ref()
            .unwrap()
            .errors
            .contains_key("title")
    );

    let ok_nested = admin
        .handle(
            AdminRequest::post(
                "/admin/audit/forms/nestedForm",
                json!({ "title": "  Valid Title  " }),
            )
            .with_header("X-Inertia", "true")
            .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(ok_nested.status, 303);
    let flashed: Flash = ok_nested.flash.clone().unwrap();
    assert!(!ok_nested.headers.contains_key("set-cookie"));

    // Next Inertia load receives the flashed notify effect (the provider keeps it in the
    // framework session between the two requests).
    let next_load = admin
        .handle(
            AdminRequest::get("/admin/audit")
                .with_header("X-Inertia", "true")
                .with_flash(flashed)
                .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(
        next_load.as_json().unwrap()["props"]["flash"]["effects"][0]["kind"],
        "notify"
    );

    // 3. P0 #1: `{ payload: ... }` unwrap on actions & inline cell edits
    let act_res = admin
        .handle(
            AdminRequest::post(
                "/admin/audit/actions/touchRow",
                json!({ "payload": { "row": { "id": 99 } } }),
            )
            .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(act_res.status, 200);
    assert_eq!(
        act_res.as_json().unwrap()["effects"][0]["message"],
        "Touched 99"
    );

    let cell_res = admin
        .handle(
            AdminRequest::post(
                "/admin/audit/cells/posts/title",
                json!({ "payload": { "id": 1, "value": "Updated Alpha" } }),
            )
            .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(cell_res.status, 200);

    // 4. P0 #2: `filters[status]=published` & `colSearch[title]=Gamma`
    let filtered = admin
        .handle(
            AdminRequest::get("/admin/audit/tables/posts")
                .with_query("filters[status]", "published")
                .with_query("colSearch[title]", "Gamma")
                .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(filtered.status, 200);
    assert_eq!(filtered.as_json().unwrap()["data"]["total"], 1);
    assert_eq!(
        filtered.as_json().unwrap()["data"]["data"][0]["title"],
        "Gamma post"
    );

    // 5. P0 #3 & P0 #6: Async select POST body + onLoad hydration + table filter options
    let sel_search = admin
        .handle(
            AdminRequest::post(
                "/admin/audit/select-options/author",
                json!({ "search": "ali", "deps": {} }),
            )
            .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(sel_search.status, 200);
    assert_eq!(
        sel_search.as_json().unwrap()["options"][0]["label"],
        "Alice"
    );

    let sel_hydrate = admin
        .handle(
            AdminRequest::post(
                "/admin/audit/select-options/author",
                json!({ "value": "2", "deps": {} }),
            )
            .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(sel_hydrate.status, 200);
    assert_eq!(sel_hydrate.as_json().unwrap()["option"]["label"], "Bob");

    let filter_opts = admin
        .handle(
            AdminRequest::post(
                "/admin/audit/tables/posts/filters/status/options",
                json!({ "search": "pub" }),
            )
            .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(filter_opts.status, 200);
    assert_eq!(
        filter_opts.as_json().unwrap()["options"][0]["value"],
        "published"
    );

    // 6. P0 #4: private upload: signed, expiring `/uploads/{field}/view` URL
    let signer = UrlSigner::new([b"app-key".to_vec()]).unwrap();
    let up_res = admin
        .handle(
            AdminRequest::post_file(
                "/admin/audit/uploads/contract",
                UploadedPart {
                    filename: "hello.txt".into(),
                    content_type: "text/plain".into(),
                    bytes: b"hi-rust".to_vec(),
                },
                json!({}),
            )
            .with_signer(signer.clone())
            .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(up_res.status, 200);
    let stored_path = up_res.as_json().unwrap()["data"]["path"]
        .as_str()
        .unwrap()
        .to_string();
    let signed_url = up_res.as_json().unwrap()["data"]["url"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(signed_url.starts_with("/admin/audit/uploads/contract/view?"));
    let view_request = |url: &str| {
        let (path, query) = url.split_once('?').unwrap();
        let mut req = AdminRequest::get(path).with_signer(signer.clone());
        for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
            req = req.with_query(k, v);
        }
        req.with_user(viewer.clone())
    };
    let view_res = admin.handle(view_request(&signed_url)).await;
    assert_eq!(view_res.status, 200);
    assert_eq!(view_res.as_bytes().unwrap(), b"hi-rust");
    assert_eq!(
        view_res
            .headers
            .get("x-content-type-options")
            .map(String::as_str),
        Some("nosniff")
    );

    // Unsigned, tampered (other file / other field) and foreign-key URLs are refused.
    let unsigned = admin
        .handle(
            AdminRequest::get("/admin/audit/uploads/contract/view")
                .with_query("path", stored_path.clone())
                .with_signer(signer.clone())
                .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(unsigned.status, 403);
    let tampered = signed_url.replace("contracts%2F", "contracts%2Fx");
    assert_eq!(admin.handle(view_request(&tampered)).await.status, 403);
    let escaped = signer.sign_upload_view("/admin/audit/uploads/contract/view", "../etc/passwd");
    assert_eq!(admin.handle(view_request(&escaped)).await.status, 403);
    let other_field = signed_url.replace("/uploads/contract/", "/uploads/avatar/");
    assert_eq!(admin.handle(view_request(&other_field)).await.status, 404);

    // 7. P0 #5: Notifications `{ data, unreadCount }`, `POST /api/notifications/{id}/read`, `DELETE /api/notifications/{id}`
    let notif_list = admin
        .handle(AdminRequest::get("/admin/api/notifications").with_user(viewer.clone()))
        .await;
    assert_eq!(notif_list.status, 200);
    assert_eq!(notif_list.as_json().unwrap()["unreadCount"], 1);
    assert_eq!(notif_list.as_json().unwrap()["data"][0]["id"], "n1");
    assert!(notif_list.as_json().unwrap()["data"][0]["readAt"].is_null());

    let mark_one = admin
        .handle(
            AdminRequest::post("/admin/api/notifications/n1/read", json!({}))
                .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(mark_one.status, 204);

    let del_one = admin
        .handle(AdminRequest::delete("/admin/api/notifications/n1").with_user(viewer.clone()))
        .await;
    assert_eq!(del_one.status, 204);
    let notif_after = admin
        .handle(AdminRequest::get("/admin/api/notifications").with_user(viewer.clone()))
        .await;
    assert_eq!(
        notif_after.as_json().unwrap()["data"]
            .as_array()
            .unwrap()
            .len(),
        0
    );

    // 8. P0 #7: Media multipart upload + download + replace + import-url validation
    let m_up = admin
        .handle(
            AdminRequest::post_file(
                "/admin/api/media/upload",
                UploadedPart {
                    filename: "pic.png".into(),
                    content_type: "image/png".into(),
                    bytes: b"PNGDATA".to_vec(),
                },
                json!({}),
            )
            .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(m_up.status, 201);
    let mid = m_up.as_json().unwrap()["id"].as_i64().unwrap();
    let m_dl = admin
        .handle(
            AdminRequest::get(format!("/admin/api/media/{mid}/download")).with_user(viewer.clone()),
        )
        .await;
    assert_eq!(m_dl.status, 200);
    assert_eq!(m_dl.as_bytes().unwrap(), b"PNGDATA");

    let m_rep = admin
        .handle(
            AdminRequest::post_file(
                format!("/admin/api/media/{mid}/replace"),
                UploadedPart {
                    filename: "pic2.png".into(),
                    content_type: "image/png".into(),
                    bytes: b"NEWBYTES".to_vec(),
                },
                json!({}),
            )
            .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(m_rep.status, 200);
    assert_eq!(m_rep.as_json().unwrap()["name"], "pic2.png");

    let bad_import = admin
        .handle(
            AdminRequest::post(
                "/admin/api/media/import-url",
                json!({ "url": "file:///etc/passwd" }),
            )
            .with_user(viewer.clone()),
        )
        .await;
    assert_eq!(bad_import.status, 422);

    // 9. P1 #7: Date/after/before, unique/exists, multi-level wildcard, trimStrings
    let date_bad = json!({ "start": "not-a-date", "end": "2026-01-01", "groups": [{ "items": [{ "code": "   " }] }] });
    let date_res = validate(
        date_bad.as_object().unwrap(),
        &[
            ("start".into(), vec!["date".into()]),
            ("end".into(), vec!["after:2026-06-01".into()]),
            ("groups.*.items.*.code".into(), vec!["required".into()]),
        ],
    )
    .await;
    let Err(ValidationFailure::Invalid(errs)) = date_res else {
        panic!("expected validation errors, got {date_res:?}");
    };
    assert!(errs.contains_key("start"));
    assert!(errs.contains_key("end"));
    assert!(errs.contains_key("groups.0.items.0.code"));

    let uniq_bad = json!({ "title": "Gamma post", "missing_id": 999 });
    let drv_errs = validate_with_driver(
        uniq_bad.as_object().unwrap(),
        &[
            ("title".into(), vec!["unique:posts,title".into()]),
            ("missing_id".into(), vec!["exists:posts,id".into()]),
        ],
        Some(driver.as_ref()),
    )
    .await;
    let Err(ValidationFailure::Invalid(drv_errs)) = drv_errs else {
        panic!("expected validation errors, got {drv_errs:?}");
    };
    assert!(drv_errs.contains_key("title"));
    assert!(drv_errs.contains_key("missing_id"));

    // 10. P1 #8: Password confirmation on ResetPasswordPage & logout callback
    let bad_reset = admin
        .handle(AdminRequest::post(
            "/admin/reset-password/tok123/forms/resetPassword",
            json!({
                "email": "a@b.com",
                "password": "password123",
                "password_confirmation": "different"
            }),
        ))
        .await;
    assert_eq!(bad_reset.status, 422);
    assert!(bad_reset.as_json().unwrap()["errors"]["password"].is_array());

    let logout_res = admin
        .handle(AdminRequest::post("/admin/logout", json!({})).with_user(viewer))
        .await;
    assert_eq!(logout_res.status, 302);
    assert!(logged_out.load(Ordering::SeqCst));
}
