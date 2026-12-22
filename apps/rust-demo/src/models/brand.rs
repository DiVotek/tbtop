use laravel::model::model;
use laravel::time::Timestamp;

#[model]
pub struct Brand {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub website: Option<String>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
