use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tbtop_admin::prelude::*;

use crate::db::{BlogStore, lexical_doc};

#[derive(Debug, Deserialize)]
struct PostRow {
    #[serde(default)]
    title: String,
    #[serde(default)]
    intro: String,
    #[serde(default)]
    slug: String,
    #[serde(default = "default_draft")]
    status: String,
    #[serde(default)]
    published: bool,
    published_at: Option<String>,
    #[serde(default)]
    views: i64,
    #[serde(default)]
    amount: i64,
    #[serde(default = "default_unassigned")]
    author: String,
    body: Option<Value>,
}

fn default_draft() -> String {
    "draft".into()
}

fn default_unassigned() -> String {
    "Unassigned".into()
}

#[derive(Debug, Deserialize)]
struct RowId {
    id: i64,
}

#[derive(Debug, Serialize)]
struct UnpublishPatch {
    status: &'static str,
    published: bool,
    published_at: Option<String>,
}

/// Shared blog article fields (mirrors PHP `PostFormFields`).
/// Uses nested `s.section(...)` inside `s.form(...)` — fields, validation rules,
/// creatable selects, and live regions are collected recursively automatically.
fn post_form_fields(s: &S, store: &Arc<BlogStore>) -> Vec<FormChild> {
    let author_options: Vec<FieldOption> = store
        .list_authors()
        .into_iter()
        .map(|(id, name)| FieldOption::new(id.to_string(), name))
        .collect();
    let store_for_author = Arc::clone(store);

    tbtop_admin::form_children![
        s.section().title("Post").schema((
            s.text("title")
                .label("Title")
                .required()
                .rules([Rule::min(3), Rule::max(200)]),
            s.text("intro").label("Intro"),
            s.slug("slug")
                .label("Slug")
                .from_field("title")
                .required()
                .rules([Rule::max(200), Rule::regex(r"^[a-z0-9-]+$")])
                .helper_text("Auto-generated from the title. Lowercase letters and hyphens only.",)
                .tooltip("Appears in the post URL, e.g. /posts/my-post-slug."),
            s.richtext("body")
                .label("Body")
                .placeholder("Write your article...")
                .embeds([Embed::new("callout")
                    .label("Callout")
                    .icon("info")
                    .summary("title")
                    .fields(fields![
                        s.text("title").label("Title").required(),
                        s.textarea("text").label("Text"),
                    ])]),
        )),
        s.section().title("Publishing").schema((
            s.select("status")
                .label("Status")
                .default_value("draft")
                .options([
                    FieldOption::new("draft", "Draft"),
                    FieldOption::new("published", "Published"),
                ])
                .rules([Rule::Required, Rule::is_in(["draft", "published"])]),
            s.boolean("published").label("Published"),
            s.date("published_at")
                .label("Published at")
                .hidden_if(Cond::equals("published", false)),
            s.number("views")
                .label("Views")
                .default_value(0)
                .rules([Rule::Integer, Rule::min(0)]),
            s.select("author_id")
                .label("Author")
                .searchable()
                .options(author_options)
                .creatable(
                    [s.text("name").label("Name").required()],
                    move |v: Map<String, Value>| {
                        let name = v.get("name").and_then(Value::as_str).unwrap_or("Author");
                        let (id, label) = store_for_author.create_author(name);
                        async move { Ok(json!({ "value": id.to_string(), "label": label })) }
                    }
                ),
        )),
        s.section().title("Sections").schema((
            s.repeater("sections")
                .label("Article sections")
                .max_items(10)
                .rules([Rule::Array])
                .fields(fields![
                    s.text("heading").label("Heading").required(),
                    s.textarea("body").label("Body"),
                    s.select("type").label("Type").options([
                        FieldOption::new("text", "Text"),
                        FieldOption::new("link", "Link"),
                    ]),
                    s.text("url")
                        .label("URL")
                        .hidden_if(Cond::not_equals("type", "link")),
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
                        .variant(TextVariant::Muted)
                }),
        )),
    ]
}

/// Admin dashboard page (`/admin`).
pub struct DashboardPage {
    pub store: Arc<BlogStore>,
}

#[async_trait]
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

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let store_for_stat = Arc::clone(&self.store);
        let posts = self.store.all_posts();
        let published_count = posts
            .iter()
            .filter(|r| r.get("published").and_then(Value::as_bool) == Some(true))
            .count();

        let stat_total = s
            .stat("Total posts")
            .value_fn(move |_| {
                let count = store_for_stat.count_posts();
                async move { Ok(json!(count)) }
            })
            .icon("file-text")
            .url(PostsIndexPage::url(&s.ctx, &[])?);

        let recent = recent_posts(s, &posts)?;
        let chart_views = s
            .line_chart("viewsByMonth")
            .x_key("month")
            .series("views", "Views")
            .query(|_| async {
                Ok(json!([
                    { "month": "Oct", "views": 980 },
                    { "month": "Nov", "views": 1640 },
                    { "month": "Dec", "views": 2352 }
                ]))
            });

        Ok(s.stack((
            s.heading("Tabletop Admin — Laravel for Rust"),
            s.display_text("SQLite-backed blog CRUD demo rendered over Inertia v3.")
                .variant(TextVariant::Muted),
            s.grid(Breakpoints::new().sm(1).md(3)).schema([
                stat_total,
                s.stat("Published")
                    .value(published_count)
                    .delta("+12%", DeltaDirection::Up)
                    .icon("check"),
                s.stat("Drafts")
                    .value(posts.len().saturating_sub(published_count))
                    .icon("pencil"),
            ]),
            s.section()
                .title("Traffic overview")
                .description("Monthly page views across published posts.")
                .schema(chart_views),
            s.section()
                .title("Recent posts")
                .schema(s.list("recentPosts").items(recent)),
        )))
    }
}

/// The dashboard's "Recent posts" list, each item linking to its detail page.
fn recent_posts(
    s: &S,
    posts: &[serde_json::Map<String, Value>],
) -> Result<Vec<ListItem>, AdminError> {
    posts
        .iter()
        .take(5)
        .map(|p| {
            let id = p.get("id").and_then(Value::as_i64).unwrap_or(1);
            let title = p.get("title").and_then(Value::as_str).unwrap_or("Untitled");
            let status = p.get("status").and_then(Value::as_str).unwrap_or("draft");
            Ok(ListItem::new(title)
                .meta(status)
                .color(if status == "published" {
                    ListItemColor::Success
                } else {
                    ListItemColor::Warning
                })
                .url(PostDetailPage::url(&s.ctx, &[("post", &id)])?))
        })
        .collect()
}

/// Posts index page (`/admin/posts`) — mirrors PHP `PostsIndexPage`.
pub struct PostsIndexPage {
    pub store: Arc<BlogStore>,
}

#[async_trait]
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

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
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
                        .rules([Rule::min(3), Rule::max(200)]),
                    s.slug("slug")
                        .label("Slug")
                        .from_field("title")
                        .required()
                        .rules([Rule::max(200), Rule::regex(r"^[a-z0-9-]+$")]),
                    s.text("intro").label("Intro"),
                ),
            )
            .record(json!({ "title": "", "slug": "", "intro": "" }));

        let quick_action = s
            .create_action(quick_form, move |ctx: ActionCtx| {
                store_quick.create_post(&ctx.form);
                async {
                    Ok(Effects::new()
                        .notify("Post created.")
                        .close_modal()
                        .refresh_table("posts"))
                }
            })
            .label("Quick create")
            .slide_over();

        let table = s
            .table("posts")
            .header_actions([quick_action, s.export_action("posts")])
            .columns([
                Column::new("id").label("ID").sticky(),
                Column::new("title")
                    .label("Title")
                    .kind("text")
                    .sortable()
                    .individually_searchable()
                    .sticky(),
                Column::new("intro")
                    .label("Intro")
                    .kind("text")
                    .line_clamp(2),
                Column::new("slug")
                    .label("Slug")
                    .kind("text")
                    .width("200px")
                    .copyable(Some("Slug copied".into()))
                    .individually_searchable(),
                Column::new("status").label("Status").badge([
                    ("published", BadgeSpec::new("Published", Color::Success)),
                    ("draft", BadgeSpec::new("Draft", Color::Warning)),
                ]),
                Column::new("published").label("Live").toggle().on_save(
                    |ctx: InlineSaveCtx| async move {
                        let msg = if ctx.value.as_bool() == Some(true) {
                            "Post published."
                        } else {
                            "Post unpublished."
                        };
                        Ok(Some(Effects::new().notify(msg).refresh_table("posts")))
                    },
                ),
                Column::new("views")
                    .label("Views")
                    .number()
                    .sortable()
                    .summarize([
                        Summary::sum().label("Total views"),
                        Summary::count().label("Posts"),
                    ]),
                Column::new("amount")
                    .label("Revenue")
                    .money("USD")
                    .summarize([Summary::sum().label("Total")]),
            ])
            .searchable(["title", "intro", "slug"])
            .filters([s.in_filter("status").options([
                FieldOption::new("draft", "Draft"),
                FieldOption::new("published", "Published"),
            ])])
            .default_sort("views", SortDir::Desc)
            .reorderable("sort_order")
            .tabs([
                Tab::new("all").label("All").count(),
                Tab::new("published")
                    .label("Published")
                    .where_eq("published", true)
                    .count(),
                Tab::new("drafts")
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
                    .on_row(move |ctx: RowCtx<RowId>| {
                        if let Some(row) = ctx.row {
                            store_dup.duplicate_post(row.id);
                        }
                        async {
                            Ok(Effects::new()
                                .notify("Post duplicated.")
                                .refresh_table("posts"))
                        }
                    }),
                s.action("delete")
                    .label("Delete")
                    .color(Color::Danger)
                    .icon("trash")
                    .confirm("Delete post?", Some("This action cannot be undone."))
                    .on_row(move |ctx: RowCtx<RowId>| {
                        if let Some(row) = ctx.row {
                            store_delete.delete_posts(&[json!(row.id)]);
                        }
                        async {
                            Ok(Effects::new()
                                .notify("Post deleted.")
                                .refresh_table("posts"))
                        }
                    }),
            ])
            .bulk_actions([s
                .action("bulkDelete")
                .label("Delete selected")
                .color(Color::Danger)
                .hidden_if(Cond::equals("role", "viewer"))
                .on_selection(move |ctx: SelectionCtx| {
                    let n = store_bulk.delete_posts(&ctx.selection);
                    async move {
                        Ok(Effects::new()
                            .notify(format!("Deleted {n} posts."))
                            .refresh_table("posts"))
                    }
                })]);

        Ok(s.stack((
            s.actions_row([s
                .action("new")
                .label("New post")
                .color(Color::Primary)
                .icon("plus")
                .url(PostCreatePage::url(&s.ctx, &[])?)]),
            table,
        )))
    }
}

/// Full article create page (`/admin/posts/new`) — mirrors PHP `PostCreatePage`.
pub struct PostCreatePage {
    pub store: Arc<BlogStore>,
}

#[async_trait]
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

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let store_create = Arc::clone(&self.store);
        let urls = s.ctx.clone();
        let index = PostsIndexPage::url(&s.ctx, &[])?;
        let mut children = post_form_fields(s, &self.store);
        children.push(
            s.actions_row([
                s.action("submit")
                    .label("Create")
                    .color(Color::Primary)
                    .submit(),
                s.action("cancel")
                    .label("Cancel")
                    .url(PostsIndexPage::url(&s.ctx, &[])?),
            ])
            .into(),
        );

        let form = s
            .form("post", children)
            .record(json!({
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
            .on_submit(move |ctx: FormSubmitCtx| {
                let id = store_create.create_post(&ctx.data);
                let edit =
                    PostEditPage::url(&urls, &[("post", &id)]).unwrap_or_else(|_| index.clone());
                async { Ok(Effects::new().notify("Post created.").redirect(edit)) }
            });

        Ok(s.stack((s.heading("New post"), form)))
    }
}

/// Full article edit page (`/admin/posts/{post}/edit`) — mirrors PHP `PostEditPage`.
pub struct PostEditPage {
    pub store: Arc<BlogStore>,
}

#[async_trait]
impl Page for PostEditPage {
    fn path(&self) -> &str {
        "posts/{post}/edit"
    }

    fn title(&self) -> &str {
        "Edit post"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let id = s
            .ctx
            .param("post")
            .and_then(|p| p.parse::<i64>().ok())
            .unwrap_or(1);
        let Some(post) = self.store.find_post(id) else {
            return Err(AdminError::not_found("Post not found."));
        };

        let store_unpublish = Arc::clone(&self.store);
        let store_save = Arc::clone(&self.store);
        let store_delete = Arc::clone(&self.store);
        let index = PostsIndexPage::url(&s.ctx, &[])?;

        let unpublish_action = s
            .action("unpublish")
            .label("Unpublish")
            .without_validation()
            .on_form(move |_: ActionCtx| {
                let patch = UnpublishPatch {
                    status: "draft",
                    published: false,
                    published_at: None,
                };
                if let Ok(Value::Object(map)) = serde_json::to_value(&patch) {
                    store_unpublish.update_post(id, &map);
                }
                async move {
                    Ok(Effects::new()
                        .notify("Post unpublished.")
                        .set_form_data(&patch))
                }
            });

        let delete_action = s
            .action("delete")
            .label("Delete")
            .color(Color::Danger)
            .confirm("Delete post?", Some("This cannot be undone."))
            .on_click(move |_| {
                store_delete.delete_posts(&[json!(id)]);
                let effects = Effects::new()
                    .notify("Post deleted.")
                    .redirect(index.clone());
                async { Ok(effects) }
            });

        let mut children: Vec<FormChild> = vec![
            s.row((
                unpublish_action,
                s.action("view")
                    .label("View article")
                    .url(PostDetailPage::url(&s.ctx, &[("post", &id)])?),
            ))
            .into(),
        ];
        children.extend(post_form_fields(s, &self.store));
        children.push(
            s.actions_row([
                s.action("save")
                    .label("Save")
                    .color(Color::Primary)
                    .submit(),
                s.action("cancel")
                    .label("Cancel")
                    .url(PostsIndexPage::url(&s.ctx, &[])?),
                delete_action,
            ])
            .into(),
        );

        let form = s
            .form("post", children)
            .record(post)
            .on_submit(move |ctx: FormSubmitCtx| {
                store_save.update_post(id, &ctx.data);
                async { Ok(Effects::new().notify("Saved.")) }
            });

        Ok(s.stack((s.heading(format!("Edit post #{id}")), form)))
    }
}

/// Read-only article detail page (`/admin/posts/{post}`) — mirrors PHP `RecordDetailPage`.
pub struct PostDetailPage {
    pub store: Arc<BlogStore>,
}

#[async_trait]
impl Page for PostDetailPage {
    fn path(&self) -> &str {
        "posts/{post}"
    }

    fn title(&self) -> &str {
        "Post detail"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let id = s
            .ctx
            .param("post")
            .and_then(|p| p.parse::<i64>().ok())
            .unwrap_or(1);
        let raw = self
            .store
            .find_post(id)
            .ok_or_else(|| AdminError::not_found("Post not found."))?;
        let post: PostRow = serde_json::from_value(Value::Object(raw))?;
        let body = post.body.unwrap_or_else(|| lexical_doc(""));
        let published_at = post.published_at.as_deref().unwrap_or("—");

        Ok(s.stack((
            s.actions_row([
                s.action("edit")
                    .label("Edit post")
                    .color(Color::Primary)
                    .icon("pencil")
                    .url(PostEditPage::url(&s.ctx, &[("post", &id)])?),
                s.action("back")
                    .label("Back to posts")
                    .url(PostsIndexPage::url(&s.ctx, &[])?),
            ]),
            s.heading(&post.title),
            s.display_text(&post.intro).variant(TextVariant::Muted),
            s.section().title("Summary").schema((
                s.display_value(json!(post.status)).badge([
                    ("published", BadgeSpec::new("Published", Color::Success)),
                    ("draft", BadgeSpec::new("Draft", Color::Warning)),
                ]),
                s.display_value(json!(post.published))
                    .boolean(Some("success"), Some("gray")),
                s.display_value(json!(post.amount)).money("USD"),
                s.display_value(json!(published_at)),
                s.display_value(json!(post.slug))
                    .copyable(Some("Slug copied")),
            )),
            s.section().title("Body").schema(s.display_richtext(body)),
            s.section().title("Metadata").schema(s.display_key_value([
                ("ID", json!(format!("#{id}"))),
                ("Author", json!(post.author)),
                ("Views", json!(post.views.to_string())),
            ])),
        )))
    }
}
