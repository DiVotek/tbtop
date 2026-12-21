//! `/admin` — stats, the latest posts, a notification, charts and the display blocks
//! (as `DashboardPage.php`).

use std::collections::BTreeMap;
use std::sync::Arc;

use laravel::prelude::*;
use serde_json::{Map, Value, json};
use tbtop_admin::prelude::*;

use super::PostsIndexPage;
use crate::models::{Post, PostStatus};

pub struct DashboardPage {
    pub notifications: Arc<InMemoryNotificationStore>,
}

#[async_trait]
impl Page for DashboardPage {
    fn path(&self) -> &str {
        ""
    }

    fn title(&self) -> &str {
        "Dashboard"
    }

    fn nav_group(&self) -> Option<&str> {
        Some("Overview")
    }

    fn icon(&self) -> Option<&str> {
        Some("home")
    }

    fn nav_sort(&self) -> i32 {
        0
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.stack((
            stats_row(s)?,
            latest_posts(s),
            notify_demo(s, Arc::clone(&self.notifications)),
            charts_grid(s),
            display_showcase(s),
        )))
    }
}

/// Live posts (not soft-deleted).
fn posts() -> laravel::db::Builder<Post> {
    Post::query().filter(Post::not_trashed())
}

async fn count(status: Option<PostStatus>) -> Result<Value, AdminError> {
    let query = match status {
        Some(status) => posts().filter(Post::status.eq(status)),
        None => posts(),
    };
    Ok(json!(query.count().await?))
}

fn stats_row(s: &S) -> Result<Node, AdminError> {
    let months = s
        .select("months")
        .options([
            FieldOption::new("1", "Last month"),
            FieldOption::new("6", "Last 6 months"),
            FieldOption::new("12", "Last year"),
        ])
        .default_value("6")
        .rule(Rule::is_in(["1", "6", "12"]));
    Ok(s.grid(4)
        .schema([
            s.stat("Total posts")
                .value_fn(|_| count(None))
                .icon("file-text")
                .url(PostsIndexPage::url(&s.ctx, &[])?),
            s.stat("Published")
                .value_fn(|_| count(Some(PostStatus::Published)))
                .icon("globe"),
            s.stat("Drafts")
                .value_fn(|_| count(Some(PostStatus::Draft)))
                .icon("pencil"),
            s.stat("Recent posts")
                .params([months])
                .value_fn(|params: Map<String, Value>| async move {
                    let months: i64 = params
                        .get("months")
                        .and_then(Value::as_str)
                        .and_then(|m| m.parse().ok())
                        // Only the periods the filter offers.
                        .filter(|m| [1, 6, 12].contains(m))
                        .unwrap_or(6);
                    let since = laravel::now().minus((months * 30).days()).timestamp();
                    let recent = posts().filter(Post::created_at.ge(since)).count().await?;
                    Ok(json!(recent))
                })
                .icon("clock"),
        ])
        .into_node())
}

fn latest_posts(s: &S) -> Node {
    s.stack((
        s.heading("Latest posts"),
        s.display_text("Refreshes every 10 seconds: a post created in another tab shows up here.")
            .variant(TextVariant::Muted),
        s.table("latestPosts")
            .source(TableSource::model::<Post>().scope(Post::deleted_at.is_null()))
            .columns([
                Column::new("title").label("Title"),
                Column::new("status").label("Status").badge([
                    ("published", BadgeSpec::new("Live", Color::Success)),
                    ("draft", BadgeSpec::new("Draft", Color::Gray)),
                ]),
                Column::new("created_at").label("Created").date("Y-m-d H:i"),
            ])
            .default_sort("id", SortDir::Desc)
            .per_page(5)
            .poll(10),
    ))
}

fn notify_demo(s: &S, notifications: Arc<InMemoryNotificationStore>) -> Node {
    let send = s
        .action("send-test-notification")
        .label("Send test notification")
        .icon("star")
        .on_click(move |_| {
            let notifications = Arc::clone(&notifications);
            async move {
                let id = format!("demo-{}", laravel::now().timestamp().as_millisecond());
                notifications.push(
                    Notification::new(id, "Welcome to the admin")
                        .body("Delivered through the header bell.")
                        .color(Color::Success)
                        .created_at(laravel::now().timestamp().to_string()),
                );
                Ok(Effects::new().notify("Test notification sent"))
            }
        });
    s.stack((
        s.heading("Notifications"),
        s.display_text("Send yourself a notification, then watch the header bell pick it up.")
            .variant(TextVariant::Muted),
        send,
    ))
}

/// Posts per period (`day`, `week`, `month`) by creation date.
async fn posts_over_time(params: Map<String, Value>) -> Result<Value, AdminError> {
    let format = match params.get("interval").and_then(Value::as_str) {
        Some("day") => "%Y-%m-%d",
        Some("week") => "%Y-W%V",
        _ => "%Y-%m",
    };
    let created = posts().pluck(Post::created_at).await?;
    let mut buckets: BTreeMap<String, u64> = BTreeMap::new();
    for at in created.into_iter().flatten() {
        *buckets.entry(at.strftime(format).to_string()).or_default() += 1;
    }
    let rows: Vec<Value> = buckets
        .into_iter()
        .map(|(period, count)| json!({ "period": period, "count": count }))
        .collect();
    Ok(Value::Array(rows))
}

async fn posts_by_status(_params: Map<String, Value>) -> Result<Value, AdminError> {
    Ok(json!([
        { "status": "Published", "total": count(Some(PostStatus::Published)).await? },
        { "status": "Draft", "total": count(Some(PostStatus::Draft)).await? },
    ]))
}

fn charts_grid(s: &S) -> Node {
    let interval = s
        .select("interval")
        .options([
            FieldOption::new("day", "Day"),
            FieldOption::new("week", "Week"),
            FieldOption::new("month", "Month"),
        ])
        .default_value("month");
    s.grid(2)
        .schema([
            s.bar_chart("byInterval")
                .x_key("period")
                .series("count", "Posts")
                .params([interval])
                .query(posts_over_time),
            s.chart(
                "byStatus",
                ChartType::Donut,
                json_map([("nameKey", json!("status"))]),
            )
            .series("total", "Posts")
            .query(posts_by_status),
        ])
        .into_node()
}

fn display_showcase(s: &S) -> Node {
    s.stack((
        s.display_divider(),
        s.heading("Display blocks"),
        s.display_text("A compact tour of every display primitive.")
            .variant(TextVariant::Muted),
        s.display_text("Body text renders at the default size.")
            .variant(TextVariant::Body),
        s.display_alert("This is an informational notice.")
            .title("Info")
            .variant("info"),
        s.display_alert("Post published successfully.")
            .title("Success")
            .variant("success"),
        s.display_alert("Draft quota is almost full.")
            .title("Warning")
            .variant("warning"),
        s.display_divider(),
        s.display_html(
            "<p><strong>HTML</strong> block: sanitized server-side, <em>safe markup</em> only.</p>",
        ),
    ))
}
