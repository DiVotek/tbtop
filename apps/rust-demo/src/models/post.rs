use laravel::db::Condition;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::User;

/// A post's editorial state (stored by its serde name).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PostStatus {
    Draft,
    Published,
}

#[model]
pub struct Post {
    pub id: i64,
    pub title: String,
    pub intro: Option<String>,
    pub slug: String,
    /// Lexical editor state.
    pub body: Option<Value>,
    #[default]
    pub status: PostStatus,
    #[default]
    pub published: bool,
    pub published_at: Option<Date>,
    #[default]
    pub views: i64,
    pub author_id: Option<i64>,
    /// Repeater items (`[{heading, body, type, url}]`).
    pub sections: Option<Value>,
    #[default]
    pub sort_order: i64,
    pub color: Option<String>,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,

    #[belongs_to]
    pub author: BelongsTo<Option<User>>,
}

impl Post {
    /// Rows not soft-deleted (`deleted_at is null`).
    pub fn not_trashed() -> Condition {
        Post::deleted_at.is_null()
    }
}
