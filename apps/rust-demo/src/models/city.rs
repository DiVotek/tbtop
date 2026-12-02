use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use super::Country;

#[model(table = "cities")]
pub struct City {
    pub id: i64,
    pub country_id: i64,
    pub name: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,

    #[belongs_to]
    pub country: BelongsTo<Country>,
}
