use laravel::db::seeder;
use laravel::model::create;

use crate::models::User;

/// The panel's admin: `admin@admin.com` / `password` (hashed by `create!`).
#[seeder]
pub async fn users() -> laravel::Result<()> {
    User::first_or_create(
        User::email.eq("admin@admin.com"),
        create!(User {
            name: "Admin",
            email: "admin@admin.com",
            password: "password",
            role: "admin",
            ..
        }),
    )
    .await?;
    Ok(())
}
