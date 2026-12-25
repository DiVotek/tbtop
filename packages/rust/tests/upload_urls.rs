//! Stored uploads ship as `{path, url}` wherever they sit: at the form's top level, in a
//! repeater row and in a modal's query data. A bare path shows its file's name beside an
//! empty thumbnail.

use serde_json::json;
use tbtop_admin::prelude::*;

mod support;
use laravel::testing::MakesHttpRequests;
use support::{InertiaVisit, User};

struct BrandPage;

#[async_trait]
impl Page for BrandPage {
    fn path(&self) -> &str {
        "brand"
    }

    fn title(&self) -> &str {
        "Brand"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let form = s
            .form(
                "brand",
                (
                    s.upload("logo").accept("image/*"),
                    s.upload("gallery").multiple(),
                    s.repeater("slides")
                        .fields([s.text("title").erase(), s.upload("image").erase()]),
                ),
            )
            .record(json!({
                "logo": "uploads/logo.png",
                "gallery": ["g/1.png"],
                "slides": [{ "title": "One", "image": "uploads/one.png" }],
            }));
        let edit = s
            .action("editLogo")
            .modal(
                "Logo",
                Some(s.form("logoForm", (s.upload("logo"),)).into_node()),
                None,
            )
            .query(
                |_: ActionCtx| async { Ok(json!({ "logo": "uploads/modal.png" })) },
                [Need::Row],
            );
        Ok(s.stack((form, edit)).into_node())
    }
}

#[tokio::test]
async fn stored_uploads_ship_with_their_urls_in_rows_and_modals() {
    let admin = TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin")).page(BrandPage);
    let app = support::app([admin]);
    let user = User::new(1, "Admin", "admin@example.com");

    let page = app.get("/admin/brand").inertia().acting_as(&user).await;
    page.assert_ok();
    let data = &page.json()["props"]["data"]["brand"];
    assert_eq!(
        data["logo"],
        json!({ "path": "uploads/logo.png", "url": "/storage/uploads/logo.png" })
    );
    assert_eq!(
        data["gallery"],
        json!([{ "path": "g/1.png", "url": "/storage/g/1.png" }])
    );
    assert_eq!(
        data["slides"],
        json!([{ "title": "One", "image": { "path": "uploads/one.png", "url": "/storage/uploads/one.png" } }])
    );
    assert!(
        data.get("image").is_none(),
        "a row field is not a top-level key"
    );

    let modal = app
        .post("/admin/brand/actions/editLogo/data")
        .acting_as(&user)
        .json(json!({ "row": { "id": 1 } }))
        .await;
    modal.assert_ok();
    assert_eq!(
        modal.json()["data"]["logo"],
        json!({ "path": "uploads/modal.png", "url": "/storage/uploads/modal.png" })
    );
}
