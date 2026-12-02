//! `/admin/posts` — the posts table (as `PostsIndexPage.php`): search, filters, tabs,
//! summaries, export, row and bulk actions, drag-reorder, inline toggle, the author through
//! its relation; and the users table.

use laravel::model::{create, update};
use serde::Deserialize;
use serde_json::{Value, json};
use tbtop_admin::prelude::*;

use super::{PostCreatePage, PostEditPage};
use crate::admin::input::opt_date;
use crate::models::{Post, PostStatus, User};

pub struct PostsIndexPage;

/// The clicked row: its key.
#[derive(Debug, Deserialize)]
struct RowKey {
    id: i64,
}

#[derive(Debug, Deserialize)]
struct QuickPost {
    title: String,
    slug: String,
}

#[derive(Debug, Deserialize)]
struct Publication {
    #[serde(default)]
    published: bool,
    #[serde(default, deserialize_with = "opt_date")]
    published_at: Option<laravel::time::civil::Date>,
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
        1
    }

    /// Drafts waiting to be published, counted in the database on every navigation render.
    async fn nav_badge(&self, _ctx: &RenderContext) -> Result<Option<NavBadge>, AdminError> {
        let drafts = Post::query()
            .filter(Post::not_trashed())
            .filter(Post::status.eq(PostStatus::Draft))
            .count()
            .await?;
        Ok((drafts > 0).then(|| NavBadge::new(drafts).color(Color::Warning)))
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.stack((
            s.actions_row([s
                .action("new")
                .label("New post")
                .color(Color::Primary)
                .icon("plus")
                .url(PostCreatePage::url(&s.ctx, &[])?)]),
            posts_table(s),
            users_table(s),
        )))
    }
}

fn posts_table(s: &S) -> TableBuilder {
    // Soft-deleted posts stay out of the listing, counts, summaries, edits and export.
    s.table_for::<Post>()
        .scope(Post::deleted_at.is_null())
        .header_actions([quick_create(s), s.export_action("posts")])
        .columns(columns())
        .searchable(["title", "intro", "slug"])
        .filters(filters(s))
        .filters_in(FiltersLayout::Modal)
        .defer_filters()
        .filters_form_columns(2)
        .tabs([
            Tab::new("all").label("All"),
            Tab::new("published")
                .label("Published")
                .where_eq("status", "published"),
            Tab::new("draft")
                .label("Draft")
                .where_eq("status", "draft")
                .count(),
        ])
        .default_sort("sort_order", SortDir::Asc)
        .reorderable("sort_order")
        .row_click("open")
        .row_actions(row_actions(s))
        .bulk_actions([
            export_action("posts-selected").label("Export selected"),
            s.action("delete-selected")
                .label("Delete selected")
                .color(Color::Danger)
                .icon("trash")
                .confirm("Delete the selected posts?", None)
                .on_selection(|ctx: SelectionCtx<Value>| async move {
                    let ids = keys(&ctx.selection);
                    let deleted = soft_delete(ids).await?;
                    Ok(Effects::new()
                        .notify(format!("Deleted {deleted} post(s)"))
                        .refresh_table("posts"))
                }),
        ])
}

fn columns() -> Vec<Column> {
    vec![
        Column::new("id").label("ID").sticky(),
        Column::new("color").label("Color").color().rounded(),
        Column::new("title")
            .label("Title")
            .kind("text")
            .sortable()
            .individually_searchable(),
        Column::new("intro")
            .label("Intro")
            .kind("text")
            .line_clamp(2)
            .width("240px"),
        Column::new("slug")
            .label("Slug")
            .kind("text")
            .copyable(Some("Slug copied!".into()))
            .individually_searchable(),
        Column::new("published")
            .label("Published")
            .toggle()
            .on_save(|ctx: InlineSaveCtx<bool>| async move {
                publish(&ctx.id, ctx.value).await?;
                let message = if ctx.value {
                    "Post published"
                } else {
                    "Post unpublished"
                };
                Ok(Some(Effects::new().notify(message).refresh_table("posts")))
            }),
        // The author's name from `users`, loaded for each page in one query; sorting and
        // searching it run as subqueries. Read-only, and nothing else of the user is read.
        Column::related(Post::author, User::name)
            .label("Author")
            .sortable()
            .searchable(),
        Column::new("status").label("Status").badge([
            ("published", BadgeSpec::new("Live", Color::Success)),
            ("draft", BadgeSpec::new("Draft", Color::Gray)),
        ]),
        Column::new("published_at")
            .label("Published")
            .date("Y-m-d")
            .sortable()
            .summarize([Summary::max().label("Latest")]),
        Column::new("views")
            .label("Views")
            .number()
            .sortable()
            .summarize([Summary::sum().label("Total"), Summary::avg()]),
    ]
}

fn filters(s: &S) -> Vec<FieldBuilder> {
    vec![
        s.in_filter("status")
            .label("Status")
            .options([
                FieldOption::new("published", "Published"),
                FieldOption::new("draft", "Draft"),
            ])
            .erase(),
        s.select("author_id")
            .label("Author")
            .query(|_| User::query())
            .label_key("name")
            .searchable()
            .erase(),
        s.daterange("published_at").label("Published date").erase(),
    ]
}

/// Quick create in a slide-over; the full form is `PostCreatePage`.
fn quick_create(s: &S) -> ActionBuilder {
    let form = s
        .form(
            "quickCreatePost",
            (
                s.text("title").label("Title").required().max(200),
                s.slug("slug")
                    .label("Slug")
                    .from_field("title")
                    .required()
                    .max(200)
                    .rule(Rule::regex(r"^[a-z0-9-]+$"))
                    .rules("unique:posts,slug"),
            ),
        )
        .record(json!({ "title": "", "slug": "" }));
    s.create_action(form, |ctx: ActionCtx<QuickPost>| async move {
        let QuickPost { title, slug } = ctx.form;
        create!(Post { title, slug, .. }).await?;
        Ok(Effects::new()
            .notify("Post created")
            .close_modal()
            .refresh_table("posts"))
    })
    .label("Quick create")
    .slide_over()
}

fn row_actions(s: &S) -> Vec<ActionBuilder> {
    let urls = s.ctx.clone();
    let edit_urls = s.ctx.clone();
    vec![
        // Row click: a per-row URL needs the row's key, so the server redirects.
        s.action("open")
            .label("Edit")
            .icon("pencil")
            .on_row(move |ctx: RowCtx<RowKey>| {
                let url = row_key(ctx.row.as_ref())
                    .and_then(|id| Ok(PostEditPage::url(&urls, &[("post", &id)])?));
                async move { Ok(Effects::new().redirect(url?)) }
            }),
        s.view_action(
            s.stack((
                s.display_text("Slug").variant(TextVariant::Subheading),
                s.display_value(Value::Null).field("slug"),
                s.display_text("Published").variant(TextVariant::Subheading),
                s.display_value(Value::Null)
                    .boolean(None, None)
                    .field("published"),
                s.display_text("Views").variant(TextVariant::Subheading),
                s.display_value(Value::Null).field("views"),
            )),
            |ctx: RowCtx<RowKey>| async move {
                let post = Post::find_or_fail(row_key(ctx.row.as_ref())?).await?;
                Ok(json!({ "slug": post.slug, "published": post.published, "views": post.views }))
            },
        )
        .modal_width(ModalSize::Xl2),
        s.edit_action(
            s.form(
                "postPublication",
                (
                    s.boolean("published").label("Published"),
                    s.date("published_at")
                        .label("Published at")
                        .nullable()
                        .rule(Rule::Date)
                        .hidden_if(Cond::equals("published", false)),
                ),
            ),
            "Edit publication",
            |ctx: RowCtx<RowKey>| async move {
                let post = Post::find_or_fail(row_key(ctx.row.as_ref())?).await?;
                Ok(json!({
                    "published": post.published,
                    "published_at": post.published_at.map(|d| d.to_string()),
                }))
            },
            |ctx: ActionCtx<Publication, RowKey>| async move {
                let mut post = Post::find_or_fail(row_key(ctx.row.as_ref())?).await?;
                post.update()
                    .published(ctx.form.published)
                    .status(status_of(ctx.form.published))
                    .published_at(ctx.form.published_at)
                    .await?;
                Ok(Effects::new()
                    .notify("Publication updated")
                    .close_modal()
                    .refresh_table("posts"))
            },
        )
        .label("Publication")
        .hidden_if(Cond::equals("published", false)),
        s.action("replicate")
            .label("Replicate")
            .icon("copy")
            .on_row(move |ctx: RowCtx<RowKey>| {
                let urls = edit_urls.clone();
                async move {
                    let post = Post::find_or_fail(row_key(ctx.row.as_ref())?).await?;
                    let slug = format!(
                        "{}-copy-{}",
                        post.slug,
                        laravel::str::random(6).to_lowercase()
                    );
                    let copy = create!(Post {
                        slug,
                        ..post.replicate()
                    })
                    .await?;
                    Ok(Effects::new()
                        .notify("Post replicated")
                        .redirect(PostEditPage::url(&urls, &[("post", &copy.id)])?))
                }
            }),
        s.action("delete")
            .label("Delete")
            .icon("trash")
            .color(Color::Danger)
            .confirm("Delete post?", Some("It moves to the trash."))
            .on_row(|ctx: RowCtx<RowKey>| async move {
                soft_delete(vec![row_key(ctx.row.as_ref())?]).await?;
                Ok(Effects::new().notify("Post deleted").refresh_table("posts"))
            }),
    ]
}

/// `User` has a password hash: the table selects only the columns it shows.
fn users_table(s: &S) -> TableBuilder {
    s.table_for::<User>()
        .columns([
            Column::new("name").label("Name").sortable(),
            Column::new("email").label("Email"),
            Column::new("role").label("Role"),
            Column::new("created_at").label("Created").date("Y-m-d"),
        ])
        .searchable(["name", "email"])
        .default_sort("created_at", SortDir::Desc)
}

fn row_key(row: Option<&RowKey>) -> Result<i64, AdminError> {
    row.map(|row| row.id)
        .ok_or_else(|| AdminError::bad_request("This action needs a row."))
}

/// Selected row keys as ids (the client may send them as text).
fn keys(selection: &[Value]) -> Vec<i64> {
    selection
        .iter()
        .filter_map(|key| match key {
            Value::Number(n) => n.as_i64(),
            Value::String(text) => text.parse().ok(),
            _ => None,
        })
        .collect()
}

fn status_of(published: bool) -> PostStatus {
    if published {
        PostStatus::Published
    } else {
        PostStatus::Draft
    }
}

/// After the inline toggle stored `published`: the status and publish date follow it.
async fn publish(key: &Value, published: bool) -> Result<(), AdminError> {
    let id = keys(std::slice::from_ref(key))
        .first()
        .copied()
        .ok_or_else(|| AdminError::bad_request("Malformed post key."))?;
    let mut post = Post::find_or_fail(id).await?;
    let published_at = published.then(laravel::time::today);
    post.update()
        .status(status_of(published))
        .published_at(published_at)
        .await?;
    Ok(())
}

/// Moves posts to the trash (`deleted_at`), as Eloquent's `SoftDeletes` does.
async fn soft_delete(ids: Vec<i64>) -> Result<u64, AdminError> {
    Ok(
        update!(Post::query().filter(Post::id.is_in(ids) & Post::not_trashed()) {
            deleted_at: laravel::now(),
        })
        .await?,
    )
}
