use std::path::PathBuf;

use serde_json::{Map, Value, json};
use tbtop_admin::prelude::*;

fn contracts_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("packages dir")
        .join("contracts")
}

fn build_kitchen_sink() -> Node {
    let ctx = RenderContext::default();
    ctx.define_ability("kitchen-sink-edit", |_, _| true);
    let s = S::with_context(ctx);

    let mut kv = Map::new();
    kv.insert("SKU".into(), json!("A-1"));
    kv.insert("Weight".into(), json!("2kg"));

    let mut by_month_opts = Map::new();
    by_month_opts.insert("data".into(), json!([{ "month": "Jan", "count": 3 }]));
    by_month_opts.insert(
        "series".into(),
        json!([{ "dataKey": "count", "label": "Posts" }]),
    );
    by_month_opts.insert("xKey".into(), json!("month"));

    let mut by_status_opts = Map::new();
    by_status_opts.insert("nameKey".into(), json!("status"));

    let mut by_interval_opts = Map::new();
    by_interval_opts.insert("xKey".into(), json!("period"));

    s.stack([
        s.display_text("Kitchen sink")
            .variant(TextVariant::Heading)
            .into_node(),
        s.display_text("Every node kind the PHP DSL can emit.")
            .variant(TextVariant::Muted)
            .into_node(),
        s.display_divider(),
        s.section()
            .title("Display primitives")
            .description("Read-only render blocks for detail/show pages.")
            .icon("monitor")
            .collapsible()
            .columns(2)
            .schema([
                s.display_value("active")
                    .badge([("active", BadgeSpec::new("Active", "success"))])
                    .into_node(),
                s.display_value(true)
                    .boolean(Some("success"), None)
                    .into_node(),
                s.display_value("shipped")
                    .icon([("shipped".into(), IconMapSpec::new("truck", Some("success")))])
                    .into_node(),
                s.display_value(12345).money("USD").into_node(),
                s.display_value("2024-03-15 10:30:00")
                    .date("Y-m-d")
                    .into_node(),
                s.display_value(1234.5).number(2).into_node(),
                s.display_value(Value::Null).field("title").into_node(),
                s.display_image("/img/cover.png")
                    .alt("Cover")
                    .caption("Figure 1")
                    .into_node(),
                s.display_image("/img/avatar.png").circular().into_node(),
                s.display_image("/img/thumb.png").square().into_node(),
                s.display_image("/files/report.pdf").as_link().into_node(),
                s.display_richtext(json!({
                    "root": {
                        "children": [
                            {
                                "children": [
                                    {
                                        "detail": 0,
                                        "format": 0,
                                        "mode": "normal",
                                        "style": "",
                                        "text": "Hello",
                                        "type": "text",
                                        "version": 1
                                    }
                                ],
                                "direction": "ltr",
                                "format": "",
                                "indent": 0,
                                "type": "paragraph",
                                "version": 1
                            }
                        ],
                        "direction": "ltr",
                        "format": "",
                        "indent": 0,
                        "type": "root",
                        "version": 1
                    }
                }))
                .into_node(),
                s.display_key_value(kv).into_node(),
            ])
            .into_node(),
        s.grid(Breakpoints::new().sm(1).md(2).lg(4))
            .schema([
                s.stat("Revenue")
                    .value(42)
                    .delta("+8%", DeltaDirection::Up)
                    .icon("dollar-sign")
                    .tooltip("Monthly revenue")
                    .url("/admin/orders")
                    .hidden_if(Cond::equals("period", "all"))
                    .into_node(),
                s.stat("Signups")
                    .value(7)
                    .value_fn(|_| async { Ok(json!(7)) })
                    .params([s
                        .select("range")
                        .options([
                            FieldOption::new("7d", "7 days"),
                            FieldOption::new("30d", "30 days"),
                        ])
                        .default_value("7d")])
                    .into_node(),
                s.chart("byMonth", ChartType::Line, by_month_opts)
                    .into_node(),
                s.chart("byStatus", ChartType::Donut, by_status_opts)
                    .query(|_| async { Ok(json!([])) })
                    .hidden_if(Cond::not_equals("view", "status"))
                    .into_node(),
                s.chart("byInterval", ChartType::Bar, by_interval_opts)
                    .query(|_| async { Ok(json!([])) })
                    .params(fields![
                        s.select("interval")
                            .options([
                                FieldOption::new("day", "Day"),
                                FieldOption::new("week", "Week"),
                                FieldOption::new("month", "Month"),
                            ])
                            .default_value("day"),
                        s.date("from"),
                    ])
                    .into_node(),
            ])
            .into_node(),
        s.section()
            .title("Recently updated")
            .url("https://example.com/changelog")
            .open_url_in_new_tab()
            .actions([s
                .action("openRecent")
                .label("Open pages")
                .url("/admin/pages")
                .link()])
            .schema([s
                .list("recent")
                .items([
                    ListItem::new("Home")
                        .meta("2h")
                        .url("/admin/pages/1")
                        .open_url_in_new_tab(),
                    s.list_item("About")
                        .color(ListItemColor::Success)
                        .url("/admin/pages/2"),
                ])
                .into_node()])
            .into_node(),
        s.section()
            .title("Form")
            .icon_pos("file-text", IconPosition::Right)
            .aside(
                s.display_text("Fill every field to see full validation coverage.")
                    .variant(TextVariant::Muted),
            )
            .schema([post_form(&s)])
            .into_node(),
        s.tabs()
            .persist_in_url("content")
            .tab(
                s.tab("main", "Main")
                    .body(s.display_text("Tab body").variant(TextVariant::Subheading))
                    .icon("star")
                    .badge("3")
                    .active(),
            )
            .tab(
                s.tab("more", "More")
                    .body(s.display_text("Second tab").variant(TextVariant::Muted)),
            )
            .tab(
                s.tab("grid", "Grid")
                    .schema([
                        s.display_text("Left").variant(TextVariant::Body),
                        s.display_text("Right").variant(TextVariant::Body),
                    ])
                    .columns(2),
            )
            .into_node(),
        posts_table(&s),
        s.actions_row(modal_actions(&s)),
        s.collapsible("Advanced options")
            .schema([s.text("meta_title").label("Meta title")])
            .into_node(),
        s.aside([s.text("sidebar_note").label("Note")]),
        s.action_group(
            "Publish actions",
            [
                s.action("publish")
                    .label("Publish")
                    .url("/admin/posts/publish"),
                s.action("preview")
                    .label("Preview")
                    .url("/admin/posts/preview")
                    .open_url_in_new_tab(),
                s.action("archive")
                    .label("Archive")
                    .handle(|_: ActionCtx| async { Ok(Effects::new()) }, [Need::Row]),
            ],
        ),
        s.flex()
            .direction(FlexDirection::Row)
            .justify(Justify::Between)
            .align(Align::Center)
            .gap(4)
            .wrap()
            .schema((s.text("flex_a"), s.text("flex_b")))
            .into_node(),
        s.row_layout()
            .gap(2)
            .class("items-center")
            .schema([
                s.logo(),
                s.nav_menu(),
                s.spacer(),
                s.locale_switcher(None),
                s.notifications(),
                s.user_menu(None),
            ])
            .into_node(),
        s.flex()
            .schema([
                s.unsaved_indicator(None),
                s.unsaved_indicator(Some("Custom label")),
            ])
            .into_node(),
    ])
}

fn post_form(s: &S) -> Node {
    let form = s
        .form(
            "post",
            vec![
                FormChild::from(
                    s.text("title")
                        .label("Title")
                        .prefix("Post")
                        .suffix("title")
                        .required()
                        .rule(Rule::Max(200.0))
                        .column_span(Breakpoints::new().sm(1).md(2)),
                ),
                FormChild::from(
                    s.otp("auth_code")
                        .label("Code")
                        .length(6)
                        .rule(Rule::Digits(6)),
                ),
                FormChild::from(
                    s.textarea("body")
                        .label("Body")
                        .helper_text("Supports Markdown.")
                        .tooltip("Write the post body here."),
                ),
                FormChild::from(
                    s.number("rating")
                        .suffix("stars")
                        .step(0.01)
                        .rules([Rule::Integer, Rule::Min(0.0), Rule::Max(5.0)])
                        .column_start(2),
                ),
                FormChild::from(s.boolean("published")),
                FormChild::from(
                    s.radio("priority").label("Priority").inline().options([
                        FieldOption::new("low", "Low").description("No rush"),
                        FieldOption::new("high", "High")
                            .description("Time sensitive")
                            .disabled(true),
                    ]),
                ),
                FormChild::from(s.radio("archived").label("Archived").boolean_options()),
                FormChild::from(
                    s.date("publishedAt")
                        .hidden_if(Cond::equals("published", false)),
                ),
                FormChild::from(
                    s.daterange("promo_window")
                        .label("Promo window")
                        .depends_on(["title"])
                        .disabled_ranges(|deps| {
                            let is_hello =
                                deps.get("title").and_then(Value::as_str) == Some("Hello");
                            vec![
                                DisabledRange::new(None, Some("2026-01-31")),
                                DisabledRange::new(Some("2026-06-10"), Some("2026-06-20")),
                                DisabledRange::new(
                                    Some(if is_hello { "2026-12-01" } else { "2026-11-01" }),
                                    None,
                                ),
                            ]
                        }),
                ),
                FormChild::from(s.time("opensAt").label("Opening time").minute_step(15)),
                FormChild::from(
                    s.time("closesAt")
                        .label("Closing time")
                        .seconds()
                        .second_step(5),
                ),
                FormChild::from(
                    s.text("video_url")
                        .input_mode(InputMode::Url)
                        .hidden_if(Cond::not_equals("type", "video")),
                ),
                FormChild::from(
                    s.text("company_name")
                        .label("Company name")
                        .required_if(Cond::equals("type", "company")),
                ),
                FormChild::from(s.text("caption").disabled_if(Cond::all([
                    Cond::equals("status", "archived"),
                    Cond::empty("published_at"),
                ]))),
                FormChild::from(
                    s.select("role")
                        .prefix("Role")
                        .options([FieldOption::new("admin", "Admin")])
                        .rule(Rule::In(vec!["admin".into(), "editor".into()])),
                ),
                FormChild::from(
                    s.select("permissions")
                        .options([
                            FieldOption::new("read", "Read"),
                            FieldOption::new("write", "Write"),
                            FieldOption::new("delete", "Delete"),
                        ])
                        .multiple()
                        .rule(Rule::In(vec![
                            "read".into(),
                            "write".into(),
                            "delete".into(),
                        ]))
                        .creatable(
                            [s.text("name").label("Permission name").required()],
                            |v: Map<String, Value>| async move {
                                let name = v.get("name").cloned().unwrap_or(Value::Null);
                                Ok(json!({ "value": name, "label": name }))
                            },
                        ),
                ),
                FormChild::from(s.select("car_id").searchable().options([
                    FieldOption::new(12, "Toyota Camry").display_image(
                        "https://cdn.example.com/cars/12.jpg",
                        Some("Sedan · AA1234BB · black"),
                    ),
                    FieldOption::new(13, "No car"),
                ])),
                FormChild::from(
                    s.select("plan")
                        .options([FieldOption::new("pro", "Pro — $49/mo")
                            .display_html("<b>Pro</b> <s>$99</s> $49/mo")]),
                ),
                FormChild::from(s.text("intro").translatable()),
                FormChild::from(
                    s.slug("slug")
                        .from_field("title")
                        .rule(Rule::regex("/^[a-z0-9-]+$/")),
                ),
                FormChild::from(
                    s.richtext("content")
                        .placeholder("Start typing…")
                        .images()
                        .embeds([Embed::new("callout")
                            .label("Callout")
                            .icon("info")
                            .summary("title")
                            .fields(fields![s.text("title").required(), s.textarea("text")])]),
                ),
                FormChild::from(
                    s.upload("attachment")
                        .label("Attachment")
                        .disk("public")
                        .directory("docs")
                        .visibility(Visibility::Public)
                        .accept("image/*")
                        .max_size(5 * 1024 * 1024)
                        .convert_to(ImageFormat::Webp)
                        .quality(80)
                        .crop_aspects(["16:9", "free"])
                        .crop_circle(),
                ),
                FormChild::from(
                    s.upload("gallery")
                        .label("Gallery")
                        .disk("public")
                        .directory("gallery")
                        .accept("image/*")
                        .max_size(5 * 1024 * 1024)
                        .multiple()
                        .max_files(5)
                        .reorderable(),
                ),
                FormChild::from(
                    s.relation("category_id")
                        .label_key("name")
                        .searchable()
                        .options_using(|_, _| async { Ok(Vec::new()) })
                        .creatable(
                            [s.text("name").label("Name").required()],
                            |v: Map<String, Value>| async move {
                                let mut out = v;
                                out.insert("id".into(), json!(1));
                                Ok(Value::Object(out))
                            },
                        ),
                ),
                FormChild::from(
                    s.repeater("sections")
                        .rules([Rule::Array, Rule::Max(10.0)])
                        .min_items(1)
                        .default_items(2)
                        .fields(fields![s.text("heading").required(), s.textarea("text")]),
                ),
                FormChild::from(
                    s.repeater("menu")
                        .collapsible()
                        .summary("label")
                        .fields(fields![
                            s.text("label").required(),
                            s.repeater("children")
                                .collapsible()
                                .summary("label")
                                .fields([s.text("label").required()]),
                        ]),
                ),
                FormChild::from(
                    s.checkboxlist("tags")
                        .options([
                            FieldOption::new("news", "News"),
                            FieldOption::new("guide", "Guide"),
                        ])
                        .rule(Rule::Array),
                ),
                FormChild::from(
                    s.togglebuttons("visibility")
                        .options([
                            FieldOption::new("public", "Public"),
                            FieldOption::new("private", "Private"),
                        ])
                        .rule(Rule::In(vec!["public".into(), "private".into()])),
                ),
                FormChild::from(
                    s.togglebuttons("channels")
                        .options([
                            FieldOption::new("email", "Email"),
                            FieldOption::new("sms", "SMS"),
                        ])
                        .multiple()
                        .rule(Rule::Array),
                ),
                FormChild::from(
                    s.slider("score")
                        .min(0)
                        .max(10)
                        .step(1)
                        .rules([Rule::Min(0.0), Rule::Max(10.0)]),
                ),
                FormChild::LiveRegion(s.live_region("titlePreview").depends_on(["title"]).render(
                    |deps| {
                        let txt = deps
                            .get("title")
                            .and_then(Value::as_str)
                            .unwrap_or("No title yet");
                        vec![
                            S::new()
                                .display_text(txt)
                                .variant(TextVariant::Muted)
                                .into_node(),
                        ]
                    },
                )),
                FormChild::Node(
                    s.actions_row([
                        s.action("save")
                            .label("Save")
                            .color("primary")
                            .keybinding("mod+s")
                            .submit(),
                        s.action("cancel").label("Cancel").url("/admin/posts"),
                    ]),
                ),
            ],
        )
        .record(json!({ "title": "Hello" }))
        .autosave("saveDraft")
        .autosave_timing(15, 90)
        .on_submit(|_: FormSubmitCtx| async { Ok(Effects::new()) });

    (form).into_node()
}

fn posts_table(s: &S) -> Node {
    let table = s
        .table("posts")
        .columns([
            Column::new("title")
                .label("Title")
                .kind("text")
                .sticky()
                .individually_searchable()
                .no_wrap()
                .description("Headline"),
            Column::text("views", "Views"),
            Column::new("published_at")
                .time("H:i")
                .label("Published time"),
            Column::new("cover").image().circular().alt("Avatar"),
            Column::new("brand_color")
                .color()
                .rounded()
                .label("Color")
                .visible_from(Breakpoint::Md),
            Column::new("excerpt")
                .label("Excerpt")
                .line_clamp(2)
                .export(Some("Summary"), false),
            Column::new("amount").money("USD").summarize([
                Summary::sum().label("Total"),
                Summary::count(),
                Summary::using(|_| json!("n/a")).label("Note"),
            ]),
            Column::new("status")
                .badge([("in_progress", BadgeSpec::new("In progress", "warning"))]),
            Column::new("published")
                .label("Published")
                .toggle()
                .on_save(|_: InlineSaveCtx| async {
                    Ok(Some(Effects::new().refresh_table("posts")))
                }),
            Column::new("title_edit")
                .label("Title (editable)")
                .text_input()
                .rules([Rule::Required, Rule::Max(200.0)])
                .on_save(|_: InlineSaveCtx| async { Ok(None) }),
            Column::new("status_edit")
                .label("Status (editable)")
                .select_column()
                .options([
                    FieldOption::new("draft", "Draft"),
                    FieldOption::new("published", "Published"),
                ])
                .rules([
                    Rule::Required,
                    Rule::In(vec!["draft".into(), "published".into()]),
                ])
                .on_save(|_: InlineSaveCtx| async { Ok(None) }),
            Column::new("price")
                .label("Price (editable)")
                .number_input()
                .step(0.01)
                .suffix("USD")
                .rules([Rule::Required, Rule::Numeric, Rule::Min(0.0)])
                .on_save(|_: InlineSaveCtx| async { Ok(None) }),
            Column::new("rank").number().prefix("#").label("Rank"),
            Column::new("view").label("View").link(
                |row| {
                    json!(format!(
                        "/admin/posts/{}",
                        row.get("id").unwrap_or(&json!(1))
                    ))
                },
                true,
                Some("external-link"),
            ),
            Column::new("car").label("Авто").group([
                Column::new("car_name").emphasized(),
                Column::new("car_plate").muted(),
            ]),
        ])
        .searchable(["title"])
        .filters([s.in_filter("status").options([
            FieldOption::new("draft", "Draft"),
            FieldOption::new("published", "Published"),
        ])])
        .defer_filters()
        .poll(30)
        .filters_in(FiltersLayout::Inline)
        .filters_form_columns(2)
        .search_placeholder("Search posts…")
        .column_toggle(false)
        .empty_state(
            "No posts yet",
            Some("Create your first post to get started."),
            Some("file-text"),
        )
        .header_actions([
            s.action("createPost")
                .label("New post")
                .icon("pencil")
                .url("/admin/posts/create"),
            s.export_action("posts"),
        ])
        .record_url(|_| json!("/admin/posts/1"))
        .open_record_url_in_new_tab()
        .default_sort("views", SortDir::Desc)
        .reorderable("sort_order")
        .groups("views", true, true)
        .tabs([
            Tab::new("all"),
            Tab::new("published")
                .label("Published")
                .icon("check")
                .tooltip("Published posts")
                .description("Live posts visible to readers")
                .where_eq("published", true)
                .count(),
        ])
        .row_actions([
            s.action("edit")
                .label("Edit")
                .icon("pencil")
                .tooltip("Edit this record")
                .hidden_if(Cond::equals("published", true))
                .authorize("kitchen-sink-edit")
                .handle(|_: ActionCtx| async { Ok(Effects::new()) }, [Need::Row]),
            s.action("delete")
                .label("Delete")
                .color("danger")
                .icon("trash")
                .disabled_if(Cond::truthy("locked"))
                .confirm("Delete?", Some("No undo."))
                .handle(|_: ActionCtx| async { Ok(Effects::new()) }, [Need::Row]),
        ])
        .bulk_actions([s
            .action("bulk-delete")
            .label("Delete selected")
            .hidden_if(Cond::equals("role", "manager"))
            .handle(
                |_: ActionCtx| async { Ok(Effects::new()) },
                [Need::Selection],
            )])
        .simple_pagination();

    (table).into_node()
}

fn modal_actions(s: &S) -> Vec<tbtop_admin::dsl::ActionBuilder> {
    let mut copy_params = Map::new();
    copy_params.insert("text".into(), json!("hi"));

    vec![
        s.action("info")
            .label("About")
            .modal(
                "About",
                Some(
                    s.display_text("Modal body")
                        .variant(TextVariant::Muted)
                        .into_node(),
                ),
                None,
            )
            .size(ButtonSize::Sm)
            .outlined(),
        s.action("details")
            .label("Details")
            .modal("Details", None, Some("More info"))
            .modal_width(ModalSize::Xl4)
            .slide_over(),
        s.action("copy")
            .label("Copy")
            .custom("clipboard", copy_params)
            .link(),
        s.edit_action(
            s.form(
                "editPost",
                vec![
                    FormChild::from(
                        s.text("title")
                            .label("Title")
                            .required()
                            .rule(Rule::Max(200.0)),
                    ),
                    FormChild::from(s.boolean("published").label("Published")),
                ],
            ),
            "Edit post",
            |_: RowCtx| async { Ok(json!({ "title": "Hello", "published": true })) },
            |_: ActionCtx| async { Ok(Effects::new()) },
        ),
        s.action("validate").label("Validate").modal(
            "Validate",
            Some(
                s.stack([s
                    .action("runValidation")
                    .label("Check")
                    .color("primary")
                    .handle(
                        |_: ActionCtx| async {
                            Ok(Effects::new().halt_modal("Title is required."))
                        },
                        [Need::Form],
                    )]),
            ),
            None,
        ),
        s.create_action(
            s.form(
                "createPost",
                vec![FormChild::from(s.text("title").label("Title").required())],
            ),
            |_: ActionCtx| async { Ok(Effects::new()) },
        ),
        s.view_action(
            s.display_value(Value::Null).field("title").into_node(),
            |_: RowCtx| async { Ok(json!({ "title": "Hello" })) },
        ),
    ]
}

#[test]
fn kitchen_sink_validates_against_structure_schema() {
    let schema_path = contracts_dir().join("structure.schema.json");
    let schema_str = std::fs::read_to_string(&schema_path).expect("read structure.schema.json");
    let schema: Value = serde_json::from_str(&schema_str).expect("parse schema");

    let validator = jsonschema::validator_for(&schema).expect("compile schema");
    let tree = build_kitchen_sink().to_value();
    let typed = build_kitchen_sink()
        .to_typed()
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(typed.to_value().expect("serialize typed"), tree);

    let errors: Vec<String> = validator
        .iter_errors(&tree)
        .map(|e| format!("{} -> {}", e.instance_path, e))
        .collect();
    assert!(
        errors.is_empty(),
        "Schema validation errors:\n{}",
        errors.join("\n")
    );
}

#[test]
fn kitchen_sink_matches_php_snapshot() {
    let fixture_path = contracts_dir().join("fixtures/kitchen-sink.json");
    let fixture_str = std::fs::read_to_string(&fixture_path).expect("read kitchen-sink.json");
    let expected: Value = serde_json::from_str(&fixture_str).expect("parse fixture");
    let actual = build_kitchen_sink().to_value();

    if actual != expected {
        let mut diffs = Vec::new();
        diff_values("", &expected, &actual, &mut diffs);
        panic!(
            "Rust kitchen-sink diverged from packages/contracts/fixtures/kitchen-sink.json ({} diffs):\n{}",
            diffs.len(),
            diffs
                .iter()
                .take(40)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    // Also verify exact key order parity (like packages/node/test/kitchenSink.test.ts).
    let expected_pretty = serde_json::to_string_pretty(&expected).unwrap();
    let actual_pretty = serde_json::to_string_pretty(&actual).unwrap();
    if actual_pretty != expected_pretty {
        let exp_lines: Vec<&str> = expected_pretty.lines().collect();
        let act_lines: Vec<&str> = actual_pretty.lines().collect();
        for (i, (e, a)) in exp_lines.iter().zip(act_lines.iter()).enumerate() {
            if e != a {
                panic!(
                    "Key-order diff at line {}:\n  expected: {}\n  actual:   {}",
                    i + 1,
                    e,
                    a
                );
            }
        }
    }
}

fn diff_values(path: &str, expected: &Value, actual: &Value, out: &mut Vec<String>) {
    if expected == actual {
        return;
    }
    match (expected, actual) {
        (Value::Object(e), Value::Object(a)) => {
            for (k, ev) in e {
                let p = format!("{path}.{k}");
                match a.get(k) {
                    Some(av) => diff_values(&p, ev, av, out),
                    None => out.push(format!("MISSING {p}: expected {ev}")),
                }
            }
            for (k, av) in a {
                if !e.contains_key(k) {
                    out.push(format!("EXTRA {path}.{k}: actual {av}"));
                }
            }
        }
        (Value::Array(e), Value::Array(a)) => {
            if e.len() != a.len() {
                out.push(format!(
                    "LEN {path}: expected {} items, got {}",
                    e.len(),
                    a.len()
                ));
            }
            for (i, (ev, av)) in e.iter().zip(a.iter()).enumerate() {
                diff_values(&format!("{path}[{i}]"), ev, av, out);
            }
        }
        _ => out.push(format!("DIFF {path}: expected {expected}, got {actual}")),
    }
}

#[test]
fn form_unsaved_guard_uses_the_client_key() {
    let s = S::new();
    let node = serde_json::to_value(s.form("a", ()).unsaved_guard(false).into_node()).unwrap();
    assert_eq!(node["options"]["guardUnsaved"], json!(false));
    assert!(node["options"].get("unsavedGuard").is_none());
}

#[test]
fn form_autosave_wire_and_off_switch() {
    let s = S::new();
    let on = serde_json::to_value(s.form("a", ()).autosave("saveDraft").into_node()).unwrap();
    assert_eq!(
        on["options"]["autosave"],
        json!({ "action": "saveDraft", "idle": 10, "max": 60 })
    );
    let off = serde_json::to_value(
        s.form("b", ())
            .autosave_timing(5, 30)
            .autosave("")
            .into_node(),
    )
    .unwrap();
    assert!(off["options"].get("autosave").is_none());
}

#[test]
#[should_panic(expected = "max must be at least")]
fn form_autosave_timing_rejects_max_below_idle() {
    let _ = S::new().form("a", ()).autosave_timing(30, 10);
}
