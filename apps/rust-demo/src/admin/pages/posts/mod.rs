//! Posts: the index table, create/edit forms and the read-only detail page.

mod create;
mod detail;
mod edit;
mod form;
mod index;

pub use create::PostCreatePage;
pub use detail::PostDetailPage;
pub use edit::PostEditPage;
pub use index::PostsIndexPage;

use tbtop_admin::prelude::*;

use crate::models::Post;

/// The post a page's `{post}` parameter names (soft-deleted posts are gone), else a `404`.
async fn find_post(s: &S) -> Result<Post, AdminError> {
    let id: i64 = s
        .ctx
        .param("post")
        .and_then(|raw| raw.parse().ok())
        .ok_or_else(|| AdminError::not_found("Post not found."))?;
    live_post(id).await
}

/// The post unless it is in the trash: what the edit page's handlers change, so a stale
/// form cannot write to a post trashed meanwhile.
async fn live_post(id: i64) -> Result<Post, AdminError> {
    Post::query()
        .filter(Post::id.eq(id) & Post::not_trashed())
        .first()
        .await?
        .ok_or_else(|| AdminError::not_found("Post not found."))
}
