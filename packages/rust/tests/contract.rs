use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tbtop_admin::dsl::FIELD_KINDS;
use tbtop_admin::prelude::*;
use tbtop_admin::server::UrlSigner;

mod support;
use laravel::crypt::{Cipher, Encrypter};
use laravel::http::client::Attachment;
use laravel::testing::MakesHttpRequests;
use support::{InertiaVisit, User};

fn contracts_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("packages dir")
        .join("contracts")
}

/// The tree also types and round-trips through the generated wire model.
fn assert_typed(tree: &Value) {
    if let Err(e) = tbtop_admin::wire::Node::round_trip(tree) {
        panic!("typed wire model rejects the tree: {e}");
    }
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
        s.upload("f_upload")
            .disk("public")
            .directory("uploads")
            .accept("image/*,.pdf"),
        s.media("f_media")
            .accept(["image/*", "application/pdf"])
            .collapsible()
            .collapsed(),
        s.relation("f_relation").label_key("name"),
        s.repeater("f_repeater").fields([s.text("item").required()]),
        s.richtext("f_richtext").images(),
        s.in_filter("f_in").options([FieldOption::new("a", "A")]),
    ];

    assert_eq!(all_fields.len(), FIELD_KINDS.len());
    for (field, expected_kind) in all_fields.iter().zip(FIELD_KINDS.iter()) {
        assert_eq!(field.kind(), *expected_kind);
    }

    let form = s.form("allFields", all_fields);
    let tree = form.into_node().to_value();
    assert_typed(&tree);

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

#[derive(Deserialize)]
struct NewCategory {
    name: String,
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
                        .options_using(|search, _| async move {
                            let all = vec![
                                FieldOption::new("rust", "Rust"),
                                FieldOption::new("php", "PHP"),
                            ];
                            Ok(all
                                .into_iter()
                                .filter(|o| {
                                    search.is_empty()
                                        || o.label.to_lowercase().contains(&search.to_lowercase())
                                })
                                .collect())
                        })
                        .creatable([s.text("name").required()], |v: NewCategory| async move {
                            Ok(json!({ "value": v.name, "label": v.name }))
                        }),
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
            .on_submit(move |ctx: FormSubmitCtx| {
                let mut row = ctx.data;
                row.insert("id".into(), json!(99));
                driver_create.insert_row("posts", row);
                async { Ok(Effects::new().notify("Saved").refresh_table("posts")) }
            });

        let stat = s.stat("Count").value_fn(|params| async move {
            let mult = params
                .get("mult")
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(1);
            Ok(json!(10 * mult))
        });

        let mut chart_opts = Map::new();
        chart_opts.insert("xKey".into(), json!("day"));
        let chart = s
            .chart("traffic", ChartType::Bar, chart_opts)
            .query(|_| async { Ok(json!([{ "day": "Mon", "hits": 5 }])) });

        let table = s
            .table("posts")
            .columns([
                Column::new("title")
                    .label("Title")
                    .kind("text")
                    .sortable()
                    .individually_searchable(),
                Column::new("status")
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
                    .on_save(|_: InlineSaveCtx| async {
                        Ok(Some(Effects::new().notify("Updated")))
                    }),
                Column::new("views")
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
            .default_sort("views", SortDir::Desc)
            .reorderable("sort_order")
            .header_actions([export_action("posts")])
            .tabs([
                Tab::new("all").label("All").count(),
                Tab::new("published")
                    .label("Published")
                    .where_eq("status", "published")
                    .count(),
            ])
            .row_actions([
                s.action("delete")
                    .label("Delete")
                    .authorize("posts.delete")
                    .handle(
                        move |ctx: ActionCtx| {
                            if let Some(id) = ctx.row.as_ref().and_then(|r| r.get("id")).cloned() {
                                driver_delete.delete_ids("posts", &[id]);
                            }
                            async { Ok(Effects::new().refresh_table("posts")) }
                        },
                        [Need::Row],
                    ),
                s.action("inspect")
                    .label("Inspect")
                    .modal("Inspect", None, None)
                    .query(
                        |ctx: ActionCtx| async move { Ok(json!({ "row": ctx.row })) },
                        [Need::Row],
                    ),
            ]);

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
    let app = support::app([admin]);
    let admin_user = User::new(1, "Admin", "admin@example.com");
    let viewer_user = User::new(2, "Viewer", "viewer@example.com");

    // 1. Guest redirects to login when require_auth is enabled
    app.get("/admin/posts")
        .await
        .assert_status(302)
        .assert_header("location", "/login");

    // 2. Inertia GET returns valid StructureNode page object
    let res = app
        .get("/admin/posts")
        .inertia()
        .acting_as(&admin_user)
        .await;
    res.assert_ok().assert_header("x-inertia", "true");
    let payload = res.json();
    assert_eq!(payload["component"], "admin/page");
    let validator = load_validator();
    assert!(validator.is_valid(&payload["props"]["structure"]));
    assert_typed(&payload["props"]["structure"]);
    // A stat's value_fn resolves at render (as PHP); without params the client never fetches it.
    let stat = find_stat(&payload["props"]["structure"], "Count").expect("the Count stat");
    assert_eq!(stat["options"]["value"], 10);
    assert!(stat["options"].get("source").is_none());

    // 3. Form validation enforces Rust-typed per-field rules + wildcard repeater rules (422)
    let bad_form = app
        .post("/admin/posts/forms/postForm")
        .acting_as(&admin_user)
        .json(json!({
            "title": "Hi",
            "slug": "INVALID SLUG!",
            "sections": [{ "heading": "" }]
        }))
        .await;
    bad_form.assert_status(422);
    let errs = &bad_form.json()["errors"];
    assert!(errs.get("title").is_some());
    assert!(errs.get("slug").is_some());
    assert!(errs.get("sections.0.heading").is_some());

    // 4. Valid form submission runs handler and returns effects
    let ok_form = app
        .post("/admin/posts/forms/postForm")
        .acting_as(&admin_user)
        .json(json!({
            "title": "  Valid Title  ",
            "slug": "valid-title",
            "sections": [{ "heading": "Intro" }],
            "is_admin": true
        }))
        .await;
    ok_form.assert_ok();
    assert_eq!(ok_form.json()["effects"][0]["kind"], "notify");
    assert_eq!(driver.all_rows("posts").len(), 4);
    // The handler sees the validated data: trimmed, undeclared keys dropped.
    let saved = driver.all_rows("posts").pop().unwrap();
    assert_eq!(saved["title"], "Valid Title");
    assert!(!saved.contains_key("is_admin"));

    // 5. Table query: default sort, filter, tab, summaries, tabCounts
    let tbl = app
        .get("/admin/posts/tables/posts?tab=published")
        .acting_as(&admin_user)
        .await;
    tbl.assert_ok();
    let tbl_json = &tbl.json()["data"];
    assert_eq!(tbl_json["total"], 2);
    assert_eq!(tbl_json["data"][0]["title"], "Alpha post");
    assert_eq!(tbl_json["summaries"]["views"][0], 450);
    assert_eq!(tbl_json["tabCounts"]["published"], 2);

    // 6. Inline edit validates column rules (422 on bad option, 200 on valid)
    app.post("/admin/posts/cells/posts/status")
        .acting_as(&admin_user)
        .json(json!({ "id": 2, "value": "bogus" }))
        .await
        .assert_status(422);
    let ok_inline = app
        .post("/admin/posts/cells/posts/status")
        .acting_as(&admin_user)
        .json(json!({ "id": 2, "value": "published" }))
        .await;
    ok_inline.assert_ok();
    assert!(ok_inline.json()["effects"].is_array());

    // 7. Reorder + CSV export
    app.post("/admin/posts/tables/posts/reorder")
        .acting_as(&admin_user)
        .json(json!({ "ids": [3, 2, 1] }))
        .await
        .assert_ok();

    let csv_res = app
        .get("/admin/posts/tables/posts/export/export")
        .acting_as(&admin_user)
        .await;
    csv_res
        .assert_ok()
        .assert_header("content-disposition", "attachment; filename=\"posts.csv\"");
    assert!(csv_res.text().starts_with("\u{FEFF}Title,Status,Views\r\n"));
    app.get("/admin/posts/tables/posts/export/delete")
        .acting_as(&admin_user)
        .await
        .assert_status(404);

    // 8. Action authorization (403 for viewer, 200 for admin) & modal query
    app.post("/admin/posts/actions/delete")
        .acting_as(&viewer_user)
        .json(json!({ "row": { "id": 99 } }))
        .await
        .assert_status(403);
    app.post("/admin/posts/actions/delete")
        .acting_as(&admin_user)
        .json(json!({ "row": { "id": 99 } }))
        .await
        .assert_ok();
    let modal_q = app
        .post("/admin/posts/actions/inspect/data")
        .acting_as(&admin_user)
        .json(json!({ "row": { "id": 1 } }))
        .await;
    modal_q.assert_ok();
    assert_eq!(modal_q.json()["data"]["row"]["id"], 1);

    // 9. Async select options, creatable mini-form, disabled ranges, live region, stat, chart, upload
    let opts = app
        .post("/admin/posts/select-options/category")
        .acting_as(&admin_user)
        .json(json!({ "search": "ru" }))
        .await;
    assert_eq!(opts.json()["options"].as_array().unwrap().len(), 1);

    let created = app
        .post("/admin/posts/select-create/category")
        .acting_as(&admin_user)
        .json(json!({ "name": "Go" }))
        .await;
    created.assert_ok();
    assert_eq!(created.json()["value"], "Go");

    let ranges = app
        .post("/admin/posts/daterange-ranges/window")
        .acting_as(&admin_user)
        .json(json!({ "deps": { "title": "VIP" } }))
        .await;
    assert_eq!(ranges.json()["ranges"][0]["from"], "2026-12-01");

    let live = app
        .post("/admin/posts/live-region/preview")
        .acting_as(&admin_user)
        .json(json!({ "deps": { "title": "Rust" } }))
        .await;
    assert_eq!(live.json()["nodes"][0]["options"]["content"], "Live: Rust");

    let stat = app
        .get("/admin/posts/data/Count?mult=3")
        .acting_as(&admin_user)
        .await;
    assert_eq!(stat.json()["data"], 30);

    let chart = app
        .get("/admin/posts/data/traffic")
        .acting_as(&admin_user)
        .await;
    assert_eq!(chart.json()["data"][0]["hits"], 5);

    let upload = app
        .post("/admin/posts/uploads/avatar")
        .acting_as(&admin_user)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(b"hello".to_vec(), "../../logo.txt"),
        )
        .await;
    upload.assert_ok();
    let stored = &upload.json()["data"];
    let stored_path = stored["path"].as_str().unwrap();
    assert!(stored_path.starts_with("avatars/") && stored_path.ends_with(".txt"));
    assert!(!stored_path.contains(".."));
    assert_eq!(stored["url"], format!("/storage/{stored_path}"));

    // An SVG is stored cleaned, as `.svg`; one that does not parse is refused.
    let svg = app
        .post("/admin/posts/uploads/avatar")
        .acting_as(&admin_user)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(br#"<svg onload="alert(1)"/>"#.to_vec(), "logo.png"),
        )
        .await;
    svg.assert_ok();
    assert!(
        svg.json()["data"]["path"]
            .as_str()
            .unwrap()
            .ends_with(".svg")
    );
    let broken = app
        .post("/admin/posts/uploads/avatar")
        .acting_as(&admin_user)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(b"<svg><g>".to_vec(), "a.svg"))
        .await;
    broken.assert_status(422);
    assert_eq!(
        broken.json()["message"],
        "This file is corrupted or is not a valid SVG."
    );
    // Active markup is refused whatever the header or name says (PHP `MimePolicy`).
    for (bytes, name, mime) in [
        (
            &b"<html><script>alert(1)</script>"[..],
            "x.html",
            "text/html",
        ),
        (b"\x89PNG\r\n\x1a\n", "x.html", "image/png"),
        (b"<!DOCTYPE html><p>", "x.txt", "text/plain"),
    ] {
        let refused = app
            .post("/admin/posts/uploads/avatar")
            .acting_as(&admin_user)
            .header("accept", "application/json")
            .attach(
                "file",
                Attachment::from_data(bytes.to_vec(), name).mime(mime),
            )
            .await;
        refused.assert_status(422);
        let message = refused.json()["message"].as_str().unwrap().to_string();
        assert!(
            message.starts_with("File type ") && message.ends_with(" is not allowed."),
            "{message}"
        );
    }

    // 10. Panel endpoints: notifications & locale
    let notifs = app
        .get("/admin/api/notifications")
        .acting_as(&admin_user)
        .await;
    let notifs_json = notifs.json();
    assert_eq!(notifs_json["unreadCount"], 1);
    let keys: Vec<&String> = notifs_json.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["data", "unreadCount"]);

    app.post("/admin/api/notifications/n1/read")
        .acting_as(&admin_user)
        .await
        .assert_status(204);
    let notifs_after = app
        .get("/admin/api/notifications")
        .acting_as(&admin_user)
        .await;
    assert_eq!(notifs_after.json()["unreadCount"], 0);

    app.get("/admin/api/notifications")
        .header("accept", "application/json")
        .await
        .assert_status(401);

    let locale_ok = app
        .post("/admin/locale")
        .acting_as(&admin_user)
        .header("referer", "/admin/posts")
        .json(json!({ "locale": "uk" }))
        .await;
    locale_ok
        .assert_status(302)
        .assert_header("location", "/admin/posts")
        .assert_session_has("tbtop.locale", "uk");

    // Unknown URL under the prefix renders the panel's `admin/error` page (404).
    let missing = app
        .get("/admin/nope")
        .inertia()
        .acting_as(&admin_user)
        .await;
    missing.assert_status(404);
    let missing_json = missing.json();
    assert_eq!(missing_json["component"], "admin/error");
    assert_eq!(missing_json["props"]["status"], 404);
    assert_eq!(missing_json["props"]["tbtop"]["panel"], "admin");
}

struct CustomChrome;
impl Chrome for CustomChrome {
    fn footer(&self, s: &S) -> Option<Node> {
        Some(
            s.display_text("Powered by Tabletop Rust")
                .variant(TextVariant::Muted)
                .into_node(),
        )
    }
}

struct BadChrome;
impl Chrome for BadChrome {
    fn header(&self, s: &S) -> Option<Node> {
        Some(
            s.action("boom")
                .on_click(|_| async { Ok(Effects::new()) })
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
            Column::new("code")
                .label("Code")
                .width("120px")
                .copyable(Some("Code copied".into())),
            Column::new("title").label("Title"),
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
    assert_typed(&table_node);

    let dv = s
        .display_value("abc-123")
        .label("API Key")
        .copyable(Some("Key copied"))
        .into_node()
        .to_value();
    assert_eq!(dv["options"]["copyable"]["message"], "Key copied");
    assert_eq!(dv["options"]["copyable"]["duration"], 2000);
    assert!(schema.validate(&dv).is_ok());
    assert_typed(&dv);

    // 2. Custom field registration & custom block
    S::register_field("rating", |name| {
        FieldBuilder::custom("rating", name).label("Star Rating")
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
    .page(
        ForgotPasswordPage::new(|_| async { Ok(Effects::new().notify("Sent")) })
            .login_url("/admin/login"),
    )
    .page(ResetPasswordPage::new(|_| async {
        Ok(Effects::new().redirect("/admin/login"))
    }))
    .page(EmailVerificationPage::new(|_| async {
        Ok(Effects::new().notify("Resent"))
    }))
    .page(TwoFactorChallengePage::new(|_| async {
        Ok(Effects::new().redirect("/admin/posts"))
    }))
    .page(
        ProfilePage::new(|_| async { Ok(Effects::new().notify("Saved")) })
            .on_update_password(|_| async { Ok(Effects::new().notify("Password updated")) }),
    );

    let app = support::app([admin]);

    // Guest can reach public LoginPage even with require_auth enabled; layout == "center", as in PHP
    let login_res = app.get("/admin/login").inertia().await;
    login_res.assert_ok();
    let login_json = login_res.json();
    assert_eq!(login_json["props"]["layout"], "center");
    assert!(schema.validate(&login_json["props"]["structure"]).is_ok());
    assert_typed(&login_json["props"]["structure"]);
    let chrome: tbtop_admin::wire::Chrome =
        serde_json::from_value(login_json["props"]["tbtop"]["chrome"].clone())
            .expect("chrome matches the typed wire model");
    assert!(chrome.footer.is_some());
    assert_eq!(
        login_json["props"]["tbtop"]["userMenuItems"][0]["label"],
        "Profile"
    );
    assert_eq!(
        login_json["props"]["tbtop"]["chrome"]["footer"]["options"]["content"],
        "Powered by Tabletop Rust"
    );

    // Login form validation fails on invalid email
    app.post("/admin/login/forms/login")
        .json(json!({ "email": "not-an-email", "password": "secret" }))
        .await
        .assert_status(422);

    // Profile page requires auth & uses admin layout
    let admin_user = User::new(1, "Admin", "admin@example.com");
    let profile_res = app
        .get("/admin/profile")
        .inertia()
        .acting_as(&admin_user)
        .await;
    profile_res.assert_ok();
    assert_eq!(profile_res.json()["props"]["layout"], "admin");
    assert!(
        schema
            .validate(&profile_res.json()["props"]["structure"])
            .is_ok()
    );
    assert_typed(&profile_res.json()["props"]["structure"]);

    // 4. XLSX export returns valid OOXML ZIP
    let xlsx_res = app
        .get("/admin/posts/tables/posts/export/export?format=xlsx")
        .acting_as(&admin_user)
        .await;
    xlsx_res.assert_ok().assert_header(
        "content-type",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    );
    let body = xlsx_res.text();
    assert!(
        body.starts_with("PK\u{3}\u{4}"),
        "must be a valid ZIP header"
    );
    assert!(body.contains("xl/worksheets/sheet1.xml"));

    // 5. MediaLibrary CRUD endpoints
    let folder_res = app
        .post("/admin/api/media/folders")
        .acting_as(&admin_user)
        .json(json!({ "name": "Banners" }))
        .await;
    folder_res.assert_status(201);
    let folder_id = folder_res.json()["id"].as_i64().unwrap();

    let upload_res = app
        .post("/admin/api/media/upload")
        .acting_as(&admin_user)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(vec![0u8; 4096], "hero.png"))
        .form([("folderId", folder_id.to_string())])
        .await;
    upload_res.assert_status(201);
    let media_id = upload_res.json()["id"].as_i64().unwrap();

    let list_res = app
        .get(format!("/admin/api/media?folder={folder_id}"))
        .acting_as(&admin_user)
        .await;
    list_res.assert_ok();
    assert_eq!(list_res.json()["total"], 1);
    assert_eq!(list_res.json()["data"][0]["name"], "hero.png");

    let patch_res = app
        .patch(format!("/admin/api/media/{media_id}"))
        .acting_as(&admin_user)
        .json(json!({ "alt": "Hero banner", "tags": ["home"] }))
        .await;
    patch_res.assert_ok();
    assert_eq!(patch_res.json()["alt"], "Hero banner");

    // A malformed list parameter is a 400, not a silently ignored filter.
    app.get("/admin/api/media?perPage=lots")
        .acting_as(&admin_user)
        .header("accept", "application/json")
        .await
        .assert_status(400);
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
async fn chrome_rejects_server_actions() {
    let admin = TabletopAdmin::new(PanelConfig::new("admin", "/admin").chrome(BadChrome))
        .page(LoginPage::new());
    let app = support::app([admin]);
    // Chrome trees are page-independent: a server action there is a 500 (logged), never rendered.
    app.get("/admin/login")
        .inertia()
        .header("accept", "application/json")
        .await
        .assert_status(500);
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct TypedPostPayload {
    title: String,
    publish_date: Option<String>,
}

#[derive(Deserialize)]
struct RowId {
    id: i64,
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
                    s.section().title("Nested section").schema((
                        s.text("title")
                            .label("Title")
                            .required()
                            .rules([Rule::min(3), Rule::regex(r"^[A-Za-z0-9 ]+$")]),
                        s.upload("contract")
                            .directory("contracts")
                            .visibility(Visibility::Private),
                        s.select("author")
                            .label("Author")
                            .searchable()
                            .options_using(|search, _deps| async move {
                                let all = vec![
                                    FieldOption::new("1", "Alice"),
                                    FieldOption::new("2", "Bob"),
                                ];
                                Ok(all
                                    .into_iter()
                                    .filter(|o| {
                                        o.label.to_lowercase().contains(&search.to_lowercase())
                                    })
                                    .collect())
                            })
                            .on_load(|vals, _| async move {
                                Ok(vals
                                    .iter()
                                    .filter_map(|v| v.as_str())
                                    .map(|id| match id {
                                        "1" => FieldOption::new("1", "Alice"),
                                        "2" => FieldOption::new("2", "Bob"),
                                        other => FieldOption::new(other, other),
                                    })
                                    .collect())
                            }),
                        s.live_region("viewsPreview")
                            .depends_on(["views"])
                            .render(|deps| {
                                S::new().display_text(format!(
                                    "Views: {}",
                                    deps.get("views").unwrap_or(&Value::Null)
                                ))
                            }),
                    )),
                    s.actions_row([
                        s.action("save")
                            .label("Save")
                            .color(Color::Primary)
                            .submit(),
                        s.action("skipVal")
                            .label("Draft")
                            .without_validation()
                            .on_form(|_: ActionCtx| async {
                                Ok(Effects::new().notify("Saved draft"))
                            }),
                    ]),
                ),
            )
            .record(json!({ "title": "Init", "views": 42 }))
            .on_submit(|ctx: FormSubmitCtx<TypedPostPayload>| async move {
                Ok(Effects::new()
                    .notify(format!("Saved {}", ctx.data.title))
                    .redirect("/admin/audit"))
            });

        let table = s
            .table("posts")
            .columns([
                Column::new("title")
                    .label("Title")
                    .export(Some("Title"), true)
                    .individually_searchable()
                    .text_input()
                    .on_save(|_: InlineSaveCtx<String>| async { Ok(None) }),
                Column::new("status").label("Status"),
                Column::new("views").label("Views").number(),
            ])
            .default_sort("views", SortDir::Desc)
            .filters([s.select("status").options_using(|search, _| async move {
                Ok(vec![
                    FieldOption::new("published", "Published"),
                    FieldOption::new("draft", "Draft"),
                ]
                .into_iter()
                .filter(|o| o.label.to_lowercase().contains(&search.to_lowercase()))
                .collect())
            })])
            .row_actions([
                s.action("touchRow")
                    .label("Touch")
                    .on_row(|ctx: RowCtx<RowId>| async move {
                        let id = ctx.row.map_or(0, |row| row.id);
                        Ok(Effects::new().notify(format!("Touched {id}")))
                    }),
                s.action("previewModal")
                    .label("Preview")
                    .modal("Preview", None, None)
                    .modal_width(ModalSize::Lg),
                s.action("secretDelete")
                    .label("Secret Delete")
                    .authorize("posts.delete")
                    .on_row(|_: RowCtx| async { Ok(Effects::new()) }),
            ]);

        let chart = s
            .line_chart("viewsByMonth")
            .x_key("month")
            .series("views", "Views")
            .query(|_| async { Ok(json!([{ "month": "Jan", "views": 100 }])) });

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
    .page(ResetPasswordPage::new(|_| async {
        Ok(Effects::new().notify("Reset"))
    }));

    let key = Encrypter::generate_key(Cipher::Aes256Cbc);
    let signer = UrlSigner::new([Encrypter::new(&key, Cipher::Aes256Cbc)
        .unwrap()
        .key()
        .to_vec()])
    .unwrap();
    let app = support::app_with_key([admin], Some(&key));
    let viewer = User::new(2, "Viewer", "viewer@example.com");

    // 1. Page renders cleanly, passes structure.schema.json (P1 #1 export on:true omitted, P1 #2 validate:false, P1 #3 stringified initialDeps, P1 #6 unauthorized table row_action filtered out!)
    let page_res = app.get("/admin/audit").inertia().acting_as(&viewer).await;
    page_res.assert_ok();
    let page_json = page_res.json();
    let structure = &page_json["props"]["structure"];
    let errs: Vec<String> = schema
        .iter_errors(structure)
        .map(|e| format!("{} -> {}", e.instance_path, e))
        .collect();
    assert!(errs.is_empty(), "Schema errors:\n{}", errs.join("\n"));
    assert_typed(structure);

    let structure_str = serde_json::to_string(structure).unwrap();
    assert!(
        !structure_str.contains("secretDelete"),
        "P1 #6: unauthorized table row action must be filtered out"
    );
    assert!(
        structure_str.contains("\"validate\":false"),
        "P1 #2: without_validation() must emit validate:false"
    );

    // 2. Auto-registration + nested form validation works (P1 #5 Inertia 303 + errors bag & flashed effects)
    let bad_nested = app
        .post("/admin/audit/forms/nestedForm")
        .inertia()
        .header("referer", "/admin/audit")
        .acting_as(&viewer)
        .json(json!({ "title": "  ab  " }))
        .await;
    bad_nested
        .assert_status(303)
        .assert_header("location", "/admin/audit");
    let with_errors = app
        .get("/admin/audit")
        .inertia()
        .acting_as(&viewer)
        .with_cookies_from(&bad_nested)
        .await;
    assert!(with_errors.json()["props"]["errors"]["title"].is_string());

    let ok_nested = app
        .post("/admin/audit/forms/nestedForm")
        .inertia()
        .acting_as(&viewer)
        .json(json!({ "title": "  Valid Title  " }))
        .await;
    ok_nested
        .assert_status(303)
        .assert_header("location", "/admin/audit");
    assert!(ok_nested.cookie("tbtop_flash").is_none());

    // Next Inertia load receives the flashed notify effect (Inertia's flash, kept in the
    // framework session between the two requests).
    let next_load = app
        .get("/admin/audit")
        .inertia()
        .acting_as(&viewer)
        .with_cookies_from(&ok_nested)
        .await;
    assert_eq!(
        next_load.json()["flash"]["tbtop.effects"][0]["kind"],
        "notify"
    );

    // 3. P0 #1: `{ payload: ... }` unwrap on actions & inline cell edits
    let act_res = app
        .post("/admin/audit/actions/touchRow")
        .acting_as(&viewer)
        .json(json!({ "payload": { "row": { "id": 99 } } }))
        .await;
    act_res.assert_ok();
    assert_eq!(act_res.json()["effects"][0]["message"], "Touched 99");

    // onSave returned no effects: the default refreshes the table (PHP RespondsWithEffects).
    let saved = app
        .post("/admin/audit/cells/posts/title")
        .acting_as(&viewer)
        .json(json!({ "payload": { "id": 1, "value": "Updated Alpha" } }))
        .await;
    saved.assert_ok();
    assert_eq!(
        saved.json()["effects"],
        json!([{ "kind": "refreshTable", "table": "posts" }])
    );

    // Typed callback data: a row that does not fit `RowCtx<RowId>` is a 400, an inline
    // edit that does not fit `InlineSaveCtx<String>` a 422 on the column, before the write.
    app.post("/admin/audit/actions/touchRow")
        .acting_as(&viewer)
        .json(json!({ "row": { "id": "x" } }))
        .await
        .assert_status(400);
    let mistyped_cell = app
        .post("/admin/audit/cells/posts/title")
        .acting_as(&viewer)
        .json(json!({ "id": 2, "value": 5 }))
        .await;
    mistyped_cell.assert_status(422);
    assert!(mistyped_cell.json()["errors"]["title"].is_array());

    // 4. P0 #2: `filters[status]=published` & `colSearch[title]=Gamma`
    let filtered = app
        .get("/admin/audit/tables/posts?filters%5Bstatus%5D=published&colSearch%5Btitle%5D=Gamma")
        .acting_as(&viewer)
        .await;
    filtered.assert_ok();
    assert_eq!(filtered.json()["data"]["total"], 1);
    assert_eq!(filtered.json()["data"]["data"][0]["title"], "Gamma post");

    // 5. P0 #3 & P0 #6: Async select POST body + onLoad hydration + table filter options
    let sel_search = app
        .post("/admin/audit/select-options/author")
        .acting_as(&viewer)
        .json(json!({ "search": "ali", "deps": {} }))
        .await;
    sel_search.assert_ok();
    assert_eq!(sel_search.json()["options"][0]["label"], "Alice");

    let sel_hydrate = app
        .post("/admin/audit/select-options/author")
        .acting_as(&viewer)
        .json(json!({ "value": "2", "deps": {} }))
        .await;
    sel_hydrate.assert_ok();
    assert_eq!(sel_hydrate.json()["option"]["label"], "Bob");

    let filter_opts = app
        .post("/admin/audit/tables/posts/filters/status/options")
        .acting_as(&viewer)
        .json(json!({ "search": "pub" }))
        .await;
    filter_opts.assert_ok();
    assert_eq!(filter_opts.json()["options"][0]["value"], "published");

    // 6. P0 #4: private upload: signed, expiring `/uploads/{field}/view` URL
    let up_res = app
        .post("/admin/audit/uploads/contract")
        .acting_as(&viewer)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(b"hi-rust".to_vec(), "hello.txt"),
        )
        .await;
    up_res.assert_ok();
    let stored_path = up_res.json()["data"]["path"].as_str().unwrap().to_string();
    let signed_url = up_res.json()["data"]["url"].as_str().unwrap().to_string();
    assert!(signed_url.starts_with("/admin/audit/uploads/contract/view?"));
    let view_res = app.get(&signed_url).acting_as(&viewer).await;
    view_res
        .assert_ok()
        .assert_header("x-content-type-options", "nosniff");
    assert_eq!(view_res.text(), "hi-rust");

    // Unsigned, tampered (other file / other field) and foreign-key URLs are refused.
    let status_of = |url: String| {
        let req = app
            .get(&url)
            .acting_as(&viewer)
            .header("accept", "application/json");
        async move { req.await.status().as_u16() }
    };
    let unsigned = format!("/admin/audit/uploads/contract/view?path={stored_path}");
    assert_eq!(status_of(unsigned).await, 403);
    let tampered = signed_url.replace("contracts%2F", "contracts%2Fx");
    assert_eq!(status_of(tampered).await, 403);
    let escaped = signer.sign_upload_view("/admin/audit/uploads/contract/view", "../etc/passwd");
    assert_eq!(status_of(escaped).await, 403);
    let foreign = UrlSigner::new([b"another-app-key".to_vec()])
        .unwrap()
        .sign_upload_view("/admin/audit/uploads/contract/view", &stored_path);
    assert_eq!(status_of(foreign).await, 403);
    let other_field = signed_url.replace("/uploads/contract/", "/uploads/avatar/");
    assert_eq!(status_of(other_field).await, 404);

    // 7. P0 #5: Notifications `{ data, unreadCount }`, `POST /api/notifications/{id}/read`, `DELETE /api/notifications/{id}`
    let notif_list = app.get("/admin/api/notifications").acting_as(&viewer).await;
    notif_list.assert_ok();
    assert_eq!(notif_list.json()["unreadCount"], 1);
    assert_eq!(notif_list.json()["data"][0]["id"], "n1");
    assert!(notif_list.json()["data"][0]["readAt"].is_null());

    app.post("/admin/api/notifications/n1/read")
        .acting_as(&viewer)
        .await
        .assert_status(204);
    app.delete("/admin/api/notifications/n1")
        .acting_as(&viewer)
        .await
        .assert_status(204);
    let notif_after = app.get("/admin/api/notifications").acting_as(&viewer).await;
    assert_eq!(notif_after.json()["data"].as_array().unwrap().len(), 0);

    // 8. P0 #7: Media multipart upload + download + replace + import-url validation
    let m_up = app
        .post("/admin/api/media/upload")
        .acting_as(&viewer)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(b"PNGDATA".to_vec(), "pic.png"),
        )
        .await;
    m_up.assert_status(201);
    let mid = m_up.json()["id"].as_i64().unwrap();
    let m_dl = app
        .get(format!("/admin/api/media/{mid}/download"))
        .acting_as(&viewer)
        .await;
    m_dl.assert_ok();
    assert_eq!(m_dl.text(), "PNGDATA");

    let m_rep = app
        .post(format!("/admin/api/media/{mid}/replace"))
        .acting_as(&viewer)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(b"NEWBYTES".to_vec(), "pic2.png"),
        )
        .await;
    m_rep.assert_ok();
    assert_eq!(m_rep.json()["name"], "pic2.png");

    app.post("/admin/api/media/import-url")
        .acting_as(&viewer)
        .json(json!({ "url": "file:///etc/passwd" }))
        .await
        .assert_status(422);
    // Active markup is refused whatever the header, name or accept list says (MimePolicy).
    for (bytes, name, mime) in [
        (
            &b"<html><script>alert(1)</script>"[..],
            "x.html",
            "text/html",
        ),
        (b"<svg onload=alert(1)/>", "x.svg", "image/svg+xml"),
        (b"<?xml version=\"1.0\"?><x/>", "x.png", "image/png"),
        (b"\x89PNG", "x.xhtml", "image/png"),
    ] {
        app.post("/admin/api/media/upload")
            .acting_as(&viewer)
            .header("accept", "application/json")
            .attach(
                "file",
                Attachment::from_data(bytes.to_vec(), name).mime(mime),
            )
            .await
            .assert_status(422);
    }
    app.post(format!("/admin/api/media/{mid}/replace"))
        .acting_as(&viewer)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(b"<html>".to_vec(), "x.html").mime("text/html"),
        )
        .await
        .assert_status(422);
    app.post("/admin/api/media/import-url")
        .acting_as(&viewer)
        .json(json!({ "url": "https://example.com/page.html" }))
        .await
        .assert_status(422);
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
    let bad_reset = app
        .post("/admin/reset-password/tok123/forms/resetPassword")
        .json(json!({
            "email": "a@b.com",
            "password": "password123",
            "password_confirmation": "different"
        }))
        .await;
    bad_reset.assert_status(422);
    assert!(bad_reset.json()["errors"]["password"].is_array());

    app.post("/admin/logout")
        .acting_as(&viewer)
        .await
        .assert_status(302);
    assert!(logged_out.load(Ordering::SeqCst));
}

/// The `stat` node labelled `label` in a serialized page.
fn find_stat<'a>(node: &'a Value, label: &str) -> Option<&'a Value> {
    match node {
        Value::Object(map) => {
            if map.get("kind").and_then(Value::as_str) == Some("stat")
                && map["options"]["label"] == label
            {
                return Some(node);
            }
            map.values().find_map(|child| find_stat(child, label))
        }
        Value::Array(items) => items.iter().find_map(|child| find_stat(child, label)),
        _ => None,
    }
}
