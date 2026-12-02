//! Seeders (as `apps/demo/database/seeders/DatabaseSeeder.php`). Each one is safe to run
//! again: it finds its rows before creating them.

mod brands;
mod locations;
mod posts;
mod users;

pub use brands::brands;
pub use locations::locations;
pub use posts::posts;
pub use users::users;

use laravel::db::seeder;

/// Seeds the demo: the admin, posts, brands, countries/cities/people and the settings row.
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    users().await?;
    posts().await?;
    brands().await?;
    locations().await?;
    crate::models::Setting::current().await?;
    Ok(())
}
