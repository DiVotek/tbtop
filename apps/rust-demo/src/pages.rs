use std::sync::Arc;

use serde_json::{Map, Value, json};
use tbtop_admin::{
    BadgeSpec, Breakpoints, Column, Cond, Effects, FieldOption, FormChild, InMemoryDriver,
    IntoNode, ListItem, Node, Page, Rule, S, SectionOpts, Summary, Tab,
};

/// Seeds sample posts into an [`InMemoryDriver`].
pub fn seed_driver() -> Arc<InMemoryDriver> {
    let rows: Vec<Map<String, Value>> = vec![
        row(json!({
            "id": 1,
            "title": "Welcome to Tabletop on Laravel for Rust",
            "slug": "welcome-laravel-rust",
            "status": "published",
            "published": true,
            "views": 1420,
            "amount": 4900,
            "sort_order": 1,
            "published_at": "2026-12-01 09:30:00"
        })),
        row(json!({
            "id": 2,
            "title": "Contract-first DSL parity",
            "slug": "contract-first-dsl",
            "status": "published",
            "published": true,
            "views": 890,
            "amount": 2500,
            "sort_order": 2,
            "published_at": "2026-12-01 11:00:00"
        })),
        row(json!({
            "id": 3,
            "title": "Draft release notes",
            "slug": "draft-release-notes",
            "status": "draft",
            "published": false,
            "views": 42,
            "amount": 0,
            "sort_order": 3,
            "published_at": "2026-12-01 14:15:00"
        })),
    ];

    Arc::new(InMemoryDriver::new().with_table("posts", rows))
}

fn row(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

/// Admin dashboard page (`/admin`).
pub struct DashboardPage {
    pub driver: Arc<InMemoryDriver>,
}

impl Page for DashboardPage {
    fn path(&self) -> &str {
        ""
    }

    fn title(&self) -> &str {
        "Dashboard"
    }

    fn icon(&self) -> Option<&str> {
        Some("layout-dashboard")
    }

    fn nav_sort(&self) -> i32 {
        0
    }

    fn structure(&self, s: &S) -> Node {
        let driver_for_stat = Arc::clone(&self.driver);
        let posts = self.driver.all_rows("posts");
        let published_count = posts
            .iter()
            .filter(|r| r.get("published").and_then(Value::as_bool) == Some(true))
            .count();

        let mut chart_opts = Map::new();
        chart_opts.insert("xKey".into(), json!("month"));
        chart_opts.insert(
            "series".into(),
            json!([{ "dataKey": "views", "label": "Views" }]),
        );

        let stat_total = s.register_stat(
            s.stat("Total posts")
                .value_fn(move |_| json!(driver_for_stat.all_rows("posts").len()))
                .icon("file-text")
                .url("/admin/posts"),
        );

        let chart_views =
            s.register_chart(s.chart("viewsByMonth", "line", chart_opts).query(|_| {
                json!([
                    { "month": "Oct", "views": 980 },
                    { "month": "Nov", "views": 1640 },
                    { "month": "Dec", "views": 2352 }
                ])
            }));

        s.stack([
            s.display_text("Tabletop Admin — Laravel for Rust")
                .variant("heading")
                .into_node(),
            s.display_text("Contract-first Rust DSL rendered over Inertia.")
                .variant("muted")
                .into_node(),
            s.grid(
                Breakpoints::new().sm(1).md(3),
                [
                    stat_total.into_node(),
                    s.stat("Published")
                        .value(published_count)
                        .delta("+12%", "up")
                        .icon("check")
                        .into_node(),
                    s.stat("Drafts")
                        .value(posts.len().saturating_sub(published_count))
                        .icon("pencil")
                        .into_node(),
                ],
            ),
            s.section(
                SectionOpts::new()
                    .title("Traffic overview")
                    .description("Monthly page views across published posts."),
                [chart_views.into_node()],
            ),
            s.section(
                SectionOpts::new().title("Recent posts"),
                [s.list("recentPosts")
                    .items(posts.iter().take(5).map(|p| {
                        let title = p.get("title").and_then(Value::as_str).unwrap_or("Untitled");
                        let status = p.get("status").and_then(Value::as_str).unwrap_or("draft");
                        ListItem::new(title)
                            .meta(status)
                            .color(if status == "published" {
                                "success"
                            } else {
                                "warning"
                            })
                            .url("/admin/posts")
                    }))
                    .into_node()],
            ),
        ])
    }
}

/// Posts management page (`/admin/posts`).
pub struct PostsPage {
    pub driver: Arc<InMemoryDriver>,
}

impl Page for PostsPage {
    fn path(&self) -> &str {
        "posts"
    }

    fn title(&self) -> &str {
        "Posts"
    }

    fn nav_group(&self) -> Option<&str> {
        Some("Content")
    }

    fn icon(&self) -> Option<&str> {
        Some("file-text")
    }

    fn nav_sort(&self) -> i32 {
        10
    }

    fn structure(&self, s: &S) -> Node {
        let driver_create = Arc::clone(&self.driver);
        let driver_delete = Arc::clone(&self.driver);
        let driver_bulk = Arc::clone(&self.driver);

        let create_form = s
            .form(
                "createPost",
                vec![
                    FormChild::Field(
                        s.text("title")
                            .label("Title")
                            .required()
                            .rules([Rule::Min(3.0), Rule::Max(200.0)]),
                    ),
                    FormChild::Field(
                        s.slug("slug")
                            .label("Slug")
                            .from_field("title")
                            .required()
                            .rule(Rule::Regex("/^[a-z0-9-]+$/".into())),
                    ),
                    FormChild::Field(
                        s.select("status")
                            .label("Status")
                            .default_value("draft")
                            .options([
                                FieldOption::new("draft", "Draft"),
                                FieldOption::new("published", "Published"),
                            ])
                            .rules([
                                Rule::Required,
                                Rule::In(vec!["draft".into(), "published".into()]),
                            ]),
                    ),
                    FormChild::Field(
                        s.number("views")
                            .label("Initial views")
                            .default_value(0)
                            .rules([Rule::Integer, Rule::Min(0.0)]),
                    ),
                    FormChild::LiveRegion(
                        s.live_region("slugPreview")
                            .depends_on(["title"])
                            .render(|deps| {
                                let title = deps
                                    .get("title")
                                    .and_then(Value::as_str)
                                    .unwrap_or("Untitled");
                                vec![
                                    S::new()
                                        .display_text(format!("Preview title: {title}"))
                                        .variant("muted")
                                        .into_node(),
                                ]
                            }),
                    ),
                    FormChild::Node(
                        s.actions_row([s
                            .action("submitPost")
                            .label("Create post")
                            .color("primary")
                            .submit()]),
                    ),
                ],
            )
            .on_submit(move |ctx| {
                let next_id = driver_create.all_rows("posts").len() as i64 + 1;
                let mut new_row = ctx.data.clone();
                let is_pub = new_row.get("status").and_then(Value::as_str) == Some("published");
                new_row.insert("id".into(), json!(next_id));
                new_row.insert("published".into(), json!(is_pub));
                new_row.insert("amount".into(), json!(0));
                new_row.insert("sort_order".into(), json!(next_id));
                driver_create.insert_row("posts", new_row);
                Effects::make()
                    .notify("Post created.")
                    .refresh_table(Some("posts".into()))
                    .reset_form(Some("createPost".into()))
            });

        let create_form = s.register_form(create_form);

        let table = s
            .table("posts")
            .columns([
                Column::make("title")
                    .label("Title")
                    .kind("text")
                    .sortable()
                    .individually_searchable()
                    .sticky(),
                Column::make("status").label("Status").badge([
                    ("published".into(), BadgeSpec::new("Published", "success")),
                    ("draft".into(), BadgeSpec::new("Draft", "warning")),
                ]),
                Column::make("published")
                    .label("Live")
                    .toggle()
                    .on_save(|_, _| Some(Effects::make().notify("Publication status updated."))),
                Column::make("views")
                    .label("Views")
                    .number()
                    .sortable()
                    .summarize([
                        Summary::sum(Some("Total views".into())),
                        Summary::count(Some("Posts".into())),
                    ]),
                Column::make("amount")
                    .label("Revenue")
                    .money("USD")
                    .summarize([Summary::sum(Some("Total".into()))]),
            ])
            .searchable(["title", "slug"])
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
                    .where_eq("published", true)
                    .count(),
                Tab::make("drafts")
                    .label("Drafts")
                    .where_eq("published", false)
                    .count(),
            ])
            .header_actions([s.export_action("posts")])
            .row_actions([s
                .action("delete")
                .label("Delete")
                .color("danger")
                .icon("trash")
                .confirm("Delete post?", Some("This action cannot be undone."))
                .handle(
                    move |ctx| {
                        if let Some(id) = ctx.row.as_ref().and_then(|r| r.get("id")).cloned() {
                            driver_delete.delete_ids("posts", &[id]);
                        }
                        Effects::make()
                            .notify("Post deleted.")
                            .refresh_table(Some("posts".into()))
                    },
                    ["row"],
                )])
            .bulk_actions([s
                .action("bulkDelete")
                .label("Delete selected")
                .color("danger")
                .hidden_if(Cond::eq("role", "viewer"))
                .handle(
                    move |ctx| {
                        let n = driver_bulk.delete_ids("posts", &ctx.selection);
                        Effects::make()
                            .notify(format!("Deleted {n} posts."))
                            .refresh_table(Some("posts".into()))
                    },
                    ["selection"],
                )]);

        let table = s.register_table(table);

        s.stack([
            s.display_text("Posts").variant("heading").into_node(),
            table.into_node(),
            s.section(
                SectionOpts::new()
                    .title("New post")
                    .description("Validated on the server with Rust-typed per-field rules.")
                    .collapsible(true),
                [create_form.into_node()],
            ),
        ])
    }
}
