//! `/admin/posts/new` — the full post form (as `PostCreatePage.php`).

use tbtop_admin::prelude::*;

use super::form::{PostInput, empty_record, sections, slug_unique};
use super::{PostEditPage, PostsIndexPage};
use crate::models::Post;

pub struct PostCreatePage;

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
        let urls = s.ctx.clone();
        let mut children = sections(s, slug_unique(None));
        children.push(
            s.actions_row([
                s.action("save")
                    .label("Create")
                    .color(Color::Primary)
                    .submit(),
                s.action("cancel")
                    .label("Cancel")
                    .url(PostsIndexPage::url(&s.ctx, &[])?),
            ])
            .into(),
        );
        let form = s.form("post", children).record(empty_record()).on_submit(
            move |ctx: FormSubmitCtx<PostInput>| {
                let urls = urls.clone();
                async move {
                    let post = Post::create().fill(ctx.data.agreeing()?).await?;
                    Ok(Effects::new()
                        .notify("Post created")
                        .redirect(PostEditPage::url(&urls, &[("post", &post.id)])?))
                }
            },
        );
        Ok(s.stack((s.heading("New post"), form)))
    }
}
