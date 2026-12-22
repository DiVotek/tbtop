use laravel::model::{HasMany, model};
use laravel::time::Timestamp;

use super::City;

#[model(table = "countries")]
pub struct Country {
    pub id: i64,
    pub name: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,

    #[has_many]
    pub cities: HasMany<City>,
}
