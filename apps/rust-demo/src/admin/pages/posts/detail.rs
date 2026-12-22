//! `/admin/posts/{post}` — a read-only record detail composed from display primitives
//! (as `RecordDetailPage.php`, here over a real post).

use serde_json::{Value, json};
use tbtop_admin::prelude::*;

use super::{PostEditPage, PostsIndexPage, find_post};
use crate::lexical;
use crate::models::User;

pub struct PostDetailPage;

#[async_trait]
impl Page for PostDetailPage {
    fn path(&self) -> &str {
        "posts/{post}"
    }

    fn title(&self) -> &str {
        "Post detail"
    }

    fn in_nav(&self) -> bool {
        false
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let post = find_post(s).await?;
        let author = match post.author_id {
            Some(id) => User::find(id).await?.map(|user| user.name),
            None => None,
        };
        let published_at = post
            .published_at
            .map_or_else(|| "—".to_string(), |date| date.to_string());
        let sections = post
            .sections
            .as_ref()
            .and_then(Value::as_array)
            .map_or(0, Vec::len);

        Ok(s.stack((
            s.actions_row([
                s.action("edit")
                    .label("Edit post")
                    .color(Color::Primary)
                    .icon("pencil")
                    .url(PostEditPage::url(&s.ctx, &[("post", &post.id)])?),
                s.action("back")
                    .label("Back to posts")
                    .url(PostsIndexPage::url(&s.ctx, &[])?),
            ]),
            s.heading(&post.title),
            s.display_text(post.intro.clone().unwrap_or_default())
                .variant(TextVariant::Muted),
            s.section().title("Summary").schema((
                s.display_value(json!(post.status)).badge([
                    ("published", BadgeSpec::new("Published", Color::Success)),
                    ("draft", BadgeSpec::new("Draft", Color::Warning)),
                ]),
                s.display_value(post.published)
                    .boolean(Some("success"), Some("gray")),
                s.display_value(published_at),
                s.display_value(post.views).number(0),
                s.display_value(post.slug.clone())
                    .copyable(Some("Slug copied!")),
            )),
            s.section()
                .title("Body")
                .schema(s.display_richtext(post.body.clone().unwrap_or_else(|| lexical::text("")))),
            s.section().title("Metadata").schema(s.display_key_value([
                ("ID", json!(format!("#{}", post.id))),
                ("Author", json!(author.unwrap_or_else(|| "—".into()))),
                (
                    "Color",
                    json!(post.color.clone().unwrap_or_else(|| "—".into())),
                ),
                ("Sections", json!(sections.to_string())),
            ])),
        )))
    }
}
