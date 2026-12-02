//! `/admin/posts/{post}/edit` — edit a post (as `PostEditPage.php`).

use laravel::model::update;
use serde_json::{Map, Value, json};
use tbtop_admin::prelude::*;

use super::form::{PostInput, record, sections, slug_unique};
use super::{PostDetailPage, PostsIndexPage, find_post};
use crate::models::{Post, PostStatus};

pub struct PostEditPage;

#[async_trait]
impl Page for PostEditPage {
    fn path(&self) -> &str {
        "posts/{post}/edit"
    }

    fn title(&self) -> &str {
        "Edit post"
    }

    fn in_nav(&self) -> bool {
        false
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let post = find_post(s).await?;
        let id = post.id;
        let index = PostsIndexPage::url(&s.ctx, &[])?;

        let unpublish = s
            .action("unpublish")
            .label("Unpublish")
            .without_validation()
            .on_form(move |_: ActionCtx<Map<String, Value>>| async move {
                let mut post = Post::find_or_fail(id).await?;
                update!(post {
                    published: false,
                    status: PostStatus::Draft,
                    published_at: None::<laravel::time::civil::Date>,
                })
                .await?;
                Ok(Effects::new().notify("Post unpublished").set_form_data(
                    json!({ "published": false, "status": "draft", "published_at": null }),
                ))
            });
        let delete_index = index.clone();
        let delete = s
            .action("delete")
            .label("Delete")
            .color(Color::Danger)
            .confirm("Delete post?", Some("It moves to the trash."))
            .on_click(move |_| {
                let index = delete_index.clone();
                async move {
                    let mut post = Post::find_or_fail(id).await?;
                    update!(post {
                        deleted_at: laravel::now()
                    })
                    .await?;
                    Ok(Effects::new().notify("Post deleted").redirect(index))
                }
            });

        let mut children: Vec<FormChild> = vec![
            s.row((
                unpublish,
                s.action("view")
                    .label("View article")
                    .url(PostDetailPage::url(&s.ctx, &[("post", &id)])?),
            ))
            .into(),
        ];
        children.extend(sections(s, slug_unique(Some(id))));
        children.push(
            s.actions_row([
                s.action("save")
                    .label("Save")
                    .color(Color::Primary)
                    .submit(),
                s.action("cancel").label("Cancel").url(index),
                delete,
            ])
            .into(),
        );

        let form = s.form("post", children).record(record(&post)).on_submit(
            move |ctx: FormSubmitCtx<PostInput>| async move {
                let mut post = Post::find_or_fail(id).await?;
                post.update().fill(ctx.data).await?;
                Ok(Effects::new().notify("Saved"))
            },
        );
        Ok(s.stack((s.heading(format!("Edit post #{id}")), form)))
    }
}
