use laravel::db::seeder;
use laravel::model::create;

use crate::models::Brand;

#[seeder]
pub async fn brands() -> laravel::Result<()> {
    let brands = [
        ("Brand", "brand", Some("https://example.com")),
        ("Acme", "acme", None),
        ("Globex", "globex", Some("https://globex.example")),
    ];
    for (name, slug, website) in brands {
        Brand::first_or_create(
            Brand::slug.eq(slug),
            create!(Brand {
                name,
                slug,
                website,
                ..
            }),
        )
        .await?;
    }
    Ok(())
}
