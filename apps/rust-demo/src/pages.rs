use std::sync::Arc;

use serde_json::{Map, Value, json};
use tbtop_admin::{
    BadgeSpec, Breakpoints, Column, Cond, Effects, Embed, FieldOption, FormChild, ListItem, Node,
    Page, Rule, S, SectionOpts, Summary, Tab,
};

use crate::db::{BlogStore, lexical_doc};

/// Shared blog article fields (mirrors PHP `PostFormFields`), kept as direct
/// `FormChild` entries so server validation, creatable selects, and live regions all resolve.
fn post_form_fields(s: &S, store: &Arc<BlogStore>) -> Vec<FormChild> {
    let author_options: Vec<FieldOption> = store
        .list_authors()
        .into_iter()
        .map(|(id, name)| FieldOption::new(id.to_string(), name))
        .collect();
    let store_for_author = Arc::clone(store);

    tbtop_admin::form_children![
        s.display_text("Post").variant("heading"),
        s.text("title")
            .label("Title")
            .required()
            .rules([Rule::Min(3.0), Rule::Max(200.0)]),
        s.text("intro").label("Intro"),
        s.slug("slug")
            .label("Slug")
            .from_field("title")
            .required()
            .rules([Rule::Max(200.0), Rule::Regex("/^[a-z0-9-]+$/".into())])
            .helper_text("Auto-generated from the title. Lowercase letters and hyphens only.")
            .tooltip("Appears in the post URL, e.g. /posts/my-post-slug."),
        s.richtext("body")
            .label("Body")
            .placeholder("Write your article...")
            .embeds([Embed::make("callout")
                .label("Callout")
                .icon("info")
                .summary("title")
                .fields([
                    s.text("title").label("Title").required(),
                    s.textarea("text").label("Text"),
                ])]),
        s.display_divider(),
        s.display_text("Publishing").variant("heading"),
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
        s.boolean("published").label("Published"),
        s.date("published_at")
            .label("Published at")
            .hidden_if(Cond::eq("published", false)),
        s.number("views")
            .label("Views")
            .default_value(0)
            .rules([Rule::Integer, Rule::Min(0.0)]),
        s.select("author_id")
            .label("Author")
            .searchable()
            .options(author_options)
            .creatable([s.text("name").label("Name").required()], move |v| {
                let name = v.get("name").and_then(Value::as_str).unwrap_or("Author");
                let (id, label) = store_for_author.create_author(name);
                json!({ "value": id.to_string(), "label": label })
            }),
        s.display_divider(),
        s.display_text("Sections").variant("heading"),
        s.repeater("sections")
            .label("Article sections")
            .max_items(10)
            .rules([Rule::Array])
            .fields([
                s.text("heading").label("Heading").required(),
                s.textarea("body").label("Body"),
                s.select("type").label("Type").options([
                    FieldOption::new("text", "Text"),
                    FieldOption::new("link", "Link"),
                ]),
                s.text("url")
                    .label("URL")
                    .hidden_if(Cond::neq("type", "link")),
            ]),
        s.live_region("slugPreview")
            .depends_on(["title"])
            .render(|deps| {
                let title = deps
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Untitled");
                S::new()
                    .display_text(format!("Live preview title: {title}"))
                    .variant("muted")
            }),
    ]
}

/// Admin dashboard page (`/admin`).
pub struct DashboardPage {
    pub store: Arc<BlogStore>,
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
        let store_for_stat = Arc::clone(&self.store);
        let posts = self.store.all_posts();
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
                .value_fn(move |_| json!(store_for_stat.count_posts()))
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

        s.stack((
            s.display_text("Tabletop Admin — Laravel for Rust")
                .variant("heading"),
            s.display_text("SQLite-backed blog CRUD demo rendered over Inertia v3.")
                .variant("muted"),
            s.grid(
                Breakpoints::new().sm(1).md(3),
                [
                    stat_total,
                    s.stat("Published")
                        .value(published_count)
                        .delta("+12%", "up")
                        .icon("check"),
                    s.stat("Drafts")
                        .value(posts.len().saturating_sub(published_count))
                        .icon("pencil"),
                ],
            ),
            s.section(
                SectionOpts::new()
                    .title("Traffic overview")
                    .description("Monthly page views across published posts."),
                chart_views,
            ),
            s.section(
                SectionOpts::new().title("Recent posts"),
                s.list("recentPosts").items(posts.iter().take(5).map(|p| {
                    let id = p.get("id").and_then(Value::as_i64).unwrap_or(1);
                    let title = p.get("title").and_then(Value::as_str).unwrap_or("Untitled");
                    let status = p.get("status").and_then(Value::as_str).unwrap_or("draft");
                    ListItem::new(title)
                        .meta(status)
                        .color(if status == "published" {
                            "success"
                        } else {
                            "warning"
                        })
                        .url(format!("/admin/posts/{id}"))
                })),
            ),
        ))
    }
}

/// Posts index page (`/admin/posts`) — mirrors PHP `PostsIndexPage`.
pub struct PostsIndexPage {
    pub store: Arc<BlogStore>,
}

impl Page for PostsIndexPage {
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

    fn nav_badge(&self) -> Option<String> {
        Some(self.store.count_posts().to_string())
    }

    fn structure(&self, s: &S) -> Node {
        let store_quick = Arc::clone(&self.store);
        let store_dup = Arc::clone(&self.store);
        let store_delete = Arc::clone(&self.store);
        let store_bulk = Arc::clone(&self.store);

        let quick_form = s
            .form(
                "quickCreatePost",
                (
                    s.text("title")
                        .label("Title")
                        .required()
                        .rules([Rule::Min(3.0), Rule::Max(200.0)]),
                    s.slug("slug")
                        .label("Slug")
                        .from_field("title")
                        .required()
                        .rules([Rule::Max(200.0), Rule::Regex("/^[a-z0-9-]+$/".into())]),
                    s.text("intro").label("Intro"),
                ),
            )
            .record_json(json!({ "title": "", "slug": "", "intro": "" }));
        let quick_action = s
            .create_action(quick_form, move |ctx| {
                store_quick.create_post(&ctx.form);
                Effects::make()
                    .notify("Post created.")
                    .close_modal()
                    .refresh_table(Some("posts".into()))
            })
            .label("Quick create")
            .slide_over();

        let table = s
            .table("posts")
            .header_actions([quick_action, s.export_action("posts")])
            .columns([
                Column::make("id").label("ID").sticky(),
                Column::make("title")
                    .label("Title")
                    .kind("text")
                    .sortable()
                    .individually_searchable()
                    .sticky(),
                Column::make("intro")
                    .label("Intro")
                    .kind("text")
                    .line_clamp(2),
                Column::make("slug")
                    .label("Slug")
                    .kind("text")
                    .width("200px")
                    .copyable(Some("Slug copied".into()))
                    .individually_searchable(),
                Column::make("status").label("Status").badge([
                    ("published".into(), BadgeSpec::new("Published", "success")),
                    ("draft".into(), BadgeSpec::new("Draft", "warning")),
                ]),
                Column::make("published")
                    .label("Live")
                    .toggle()
                    .on_save(|_, value| {
                        let msg = if value.as_bool() == Some(true) {
                            "Post published."
                        } else {
                            "Post unpublished."
                        };
                        Some(
                            Effects::make()
                                .notify(msg)
                                .refresh_table(Some("posts".into())),
                        )
                    }),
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
            .searchable(["title", "intro", "slug"])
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
            .row_actions([
                s.action("view")
                    .label("View")
                    .icon("eye")
                    .url("/admin/posts/{id}"),
                s.action("edit")
                    .label("Edit")
                    .icon("pencil")
                    .url("/admin/posts/{id}/edit"),
                s.action("duplicate")
                    .label("Duplicate")
                    .icon("copy")
                    .handle(
                        move |ctx| {
                            if let Some(id) = ctx
                                .row
                                .as_ref()
                                .and_then(|r| r.get("id"))
                                .and_then(Value::as_i64)
                            {
                                store_dup.duplicate_post(id);
                            }
                            Effects::make()
                                .notify("Post duplicated.")
                                .refresh_table(Some("posts".into()))
                        },
                        ["row"],
                    ),
                s.action("delete")
                    .label("Delete")
                    .color("danger")
                    .icon("trash")
                    .confirm("Delete post?", Some("This action cannot be undone."))
                    .handle(
                        move |ctx| {
                            if let Some(id) = ctx.row.as_ref().and_then(|r| r.get("id")).cloned() {
                                store_delete.delete_posts(&[id]);
                            }
                            Effects::make()
                                .notify("Post deleted.")
                                .refresh_table(Some("posts".into()))
                        },
                        ["row"],
                    ),
            ])
            .bulk_actions([s
                .action("bulkDelete")
                .label("Delete selected")
                .color("danger")
                .hidden_if(Cond::eq("role", "viewer"))
                .handle(
                    move |ctx| {
                        let n = store_bulk.delete_posts(&ctx.selection);
                        Effects::make()
                            .notify(format!("Deleted {n} posts."))
                            .refresh_table(Some("posts".into()))
                    },
                    ["selection"],
                )]);

        let table = s.register_table(table);

        s.stack((
            s.actions_row([s
                .action("new")
                .label("New post")
                .color("primary")
                .icon("plus")
                .url("/admin/posts/new")]),
            table,
        ))
    }
}

/// Full article create page (`/admin/posts/new`) — mirrors PHP `PostCreatePage`.
pub struct PostCreatePage {
    pub store: Arc<BlogStore>,
}

impl Page for PostCreatePage {
    fn path(&self) -> &str {
        "posts/new"
    }

    fn title(&self) -> &str {
        "New post"
    }

    fn in_nav(&self) -> bool {
        false
    }

    fn structure(&self, s: &S) -> Node {
        let store_create = Arc::clone(&self.store);
        let mut children = post_form_fields(s, &self.store);
        children.push(
            s.actions_row([
                s.action("submit").label("Create").color("primary").submit(),
                s.action("cancel").label("Cancel").url("/admin/posts"),
            ])
            .into(),
        );

        let form = s
            .form("post", children)
            .record_json(json!({
                "title": "",
                "intro": "",
                "slug": "",
                "body": lexical_doc(""),
                "status": "draft",
                "published": false,
                "published_at": null,
                "views": 0,
                "author_id": "1",
                "sections": [],
            }))
            .on_submit(move |ctx| {
                let id = store_create.create_post(&ctx.data);
                Effects::make()
                    .notify("Post created.")
                    .redirect(format!("/admin/posts/{id}/edit"))
            });
        let form = s.register_form(form);

        s.stack((s.display_text("New post").variant("heading"), form))
    }
}

/// Full article edit page (`/admin/posts/{post}/edit`) — mirrors PHP `PostEditPage`.
pub struct PostEditPage {
    pub store: Arc<BlogStore>,
}

impl Page for PostEditPage {
    fn path(&self) -> &str {
        "posts/{post}/edit"
    }

    fn title(&self) -> &str {
        "Edit post"
    }

    fn structure(&self, s: &S) -> Node {
        let id = s
            .ctx
            .param("post")
            .and_then(|p| p.parse::<i64>().ok())
            .unwrap_or(1);
        let Some(post) = self.store.find_post(id) else {
            return s.stack((
                s.display_alert("Post not found.").variant("danger"),
                s.actions_row([s.action("back").label("Back to posts").url("/admin/posts")]),
            ));
        };

        let store_unpublish = Arc::clone(&self.store);
        let store_save = Arc::clone(&self.store);
        let store_delete = Arc::clone(&self.store);

        let unpublish_action = s.register_action(
            s.action("unpublish")
                .label("Unpublish")
                .without_validation()
                .handle(
                    move |_| {
                        let mut patch = Map::new();
                        patch.insert("status".into(), json!("draft"));
                        patch.insert("published".into(), json!(false));
                        patch.insert("published_at".into(), Value::Null);
                        store_unpublish.update_post(id, &patch);
                        Effects::make()
                            .notify("Post unpublished.")
                            .set_form_data(patch)
                    },
                    ["form"],
                ),
        );

        let delete_action = s.register_action(
            s.action("delete")
                .label("Delete")
                .color("danger")
                .confirm("Delete post?", Some("This cannot be undone."))
                .handle(
                    move |_| {
                        store_delete.delete_posts(&[json!(id)]);
                        Effects::make()
                            .notify("Post deleted.")
                            .redirect("/admin/posts")
                    },
                    Vec::<&str>::new(),
                ),
        );

        let mut children: Vec<FormChild> = vec![
            s.row((
                unpublish_action,
                s.action("view")
                    .label("View article")
                    .url(format!("/admin/posts/{id}")),
            ))
            .into(),
        ];
        children.extend(post_form_fields(s, &self.store));
        children.push(
            s.actions_row([
                s.action("save").label("Save").color("primary").submit(),
                s.action("cancel").label("Cancel").url("/admin/posts"),
                delete_action,
            ])
            .into(),
        );

        let form = s.form("post", children).record(post).on_submit(move |ctx| {
            store_save.update_post(id, &ctx.data);
            Effects::make().notify("Saved.")
        });
        let form = s.register_form(form);

        s.stack((
            s.display_text(format!("Edit post #{id}"))
                .variant("heading"),
            form,
        ))
    }
}

/// Read-only article detail page (`/admin/posts/{post}`) — mirrors PHP `RecordDetailPage`.
pub struct PostDetailPage {
    pub store: Arc<BlogStore>,
}

impl Page for PostDetailPage {
    fn path(&self) -> &str {
        "posts/{post}"
    }

    fn title(&self) -> &str {
        "Post detail"
    }

    fn structure(&self, s: &S) -> Node {
        let id = s
            .ctx
            .param("post")
            .and_then(|p| p.parse::<i64>().ok())
            .unwrap_or(1);
        let Some(post) = self.store.find_post(id) else {
            return s.stack((
                s.display_alert("Post not found.").variant("danger"),
                s.actions_row([s.action("back").label("Back to posts").url("/admin/posts")]),
            ));
        };

        let title = post
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Untitled");
        let intro = post.get("intro").and_then(Value::as_str).unwrap_or("");
        let slug = post.get("slug").and_then(Value::as_str).unwrap_or("");
        let status = post
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("draft");
        let published = post
            .get("published")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let published_at = post
            .get("published_at")
            .and_then(Value::as_str)
            .unwrap_or("—");
        let views = post.get("views").and_then(Value::as_i64).unwrap_or(0);
        let amount = post.get("amount").and_then(Value::as_i64).unwrap_or(0);
        let author = post
            .get("author")
            .and_then(Value::as_str)
            .unwrap_or("Unassigned");
        let body = post.get("body").cloned().unwrap_or_else(|| lexical_doc(""));

        let mut meta = Map::new();
        meta.insert("ID".into(), json!(format!("#{id}")));
        meta.insert("Author".into(), json!(author));
        meta.insert("Views".into(), json!(views.to_string()));

        s.stack((
            s.actions_row([
                s.action("edit")
                    .label("Edit post")
                    .color("primary")
                    .icon("pencil")
                    .url(format!("/admin/posts/{id}/edit")),
                s.action("back").label("Back to posts").url("/admin/posts"),
            ]),
            s.display_text(title).variant("heading"),
            s.display_text(intro).variant("muted"),
            s.section(
                SectionOpts::new().title("Summary"),
                (
                    s.display_value(json!(status)).badge([
                        ("published".into(), BadgeSpec::new("Published", "success")),
                        ("draft".into(), BadgeSpec::new("Draft", "warning")),
                    ]),
                    s.display_value(json!(published))
                        .boolean(Some("success"), Some("gray")),
                    s.display_value(json!(amount)).money("USD"),
                    s.display_value(json!(published_at)),
                    s.display_value(json!(slug)),
                ),
            ),
            s.section(SectionOpts::new().title("Body"), s.display_richtext(body)),
            s.section(
                SectionOpts::new().title("Metadata"),
                s.display_key_value(meta),
            ),
        ))
    }
}
