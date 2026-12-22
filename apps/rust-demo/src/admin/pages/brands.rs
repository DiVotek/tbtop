//! `/admin/brands` — the brands table (as `BrandsIndexPage.php`).

use tbtop_admin::prelude::*;

use crate::models::Brand;

pub struct BrandsIndexPage;

#[async_trait]
impl Page for BrandsIndexPage {
    fn path(&self) -> &str {
        "brands"
    }

    fn title(&self) -> &str {
        "Brands"
    }

    fn nav_group(&self) -> Option<&str> {
        Some("Content")
    }

    fn icon(&self) -> Option<&str> {
        Some("star")
    }

    fn nav_sort(&self) -> i32 {
        2
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.stack((s
            .table_for::<Brand>()
            .columns([
                Column::new("name").label("Name").kind("text").sortable(),
                Column::new("slug").label("Slug").kind("text"),
                Column::new("website").label("Website").kind("text"),
            ])
            .searchable(["name"])
            .default_sort("id", SortDir::Asc)
            .per_page(25),)))
    }
}
