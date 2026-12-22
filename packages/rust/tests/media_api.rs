//! The media API's size limit and URL import (PHP `MediaUploadLimit`, `UrlFetcher`).

use laravel::http::client::{self, Attachment};
use laravel::testing::MakesHttpRequests;
use serde_json::json;
use tbtop_admin::prelude::*;

mod support;
use support::User;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

fn app(config: PanelConfig) -> laravel::Application {
    support::app([TabletopAdmin::in_memory(config)])
}

fn admin() -> User {
    User::new(1, "Admin", "admin@example.com")
}

#[tokio::test]
async fn an_upload_over_ten_megabytes_is_refused() {
    let app = app(PanelConfig::new("admin", "/admin"));
    let mib = 1024 * 1024;

    let refused = app
        .post("/admin/api/media/upload")
        .acting_as(&admin())
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(vec![0u8; 11 * mib], "big.png"),
        )
        .await;
    refused.assert_status(422);
    assert_eq!(
        refused.json()["errors"]["file"][0],
        "The file field must not be greater than 10240 kilobytes."
    );

    app.post("/admin/api/media/upload")
        .acting_as(&admin())
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(vec![0u8; 10 * mib], "max.png"),
        )
        .await
        .assert_status(201);
}

#[tokio::test]
async fn the_limit_applies_to_a_replace_and_follows_the_panel_config() {
    let app = app(PanelConfig::new("admin", "/admin").media_max_size(1024));
    let up = app
        .post("/admin/api/media/upload")
        .acting_as(&admin())
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(vec![0u8; 1024], "a.png"))
        .await;
    up.assert_status(201);
    let id = up.json()["id"].as_i64().unwrap();

    app.post(format!("/admin/api/media/{id}/replace"))
        .acting_as(&admin())
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(vec![0u8; 1025], "b.png"))
        .await
        .assert_status(422);
}

#[tokio::test]
async fn an_import_downloads_and_stores_the_file() {
    let app = app(PanelConfig::new("admin", "/admin"));
    app.scope(async || {
        let http = client::fake().with(
            "93.184.216.34/*",
            client::response()
                .header("content-type", "image/png")
                .body(PNG.to_vec()),
        );

        let res = app
            .post("/admin/api/media/import-url")
            .acting_as(&admin())
            .json(json!({ "url": "http://93.184.216.34/img/logo.png" }))
            .await;
        res.assert_status(201);
        let item = res.json();
        assert_eq!(item["name"], "logo.png");
        assert_eq!(item["mime"], "image/png");
        assert_eq!(item["size"], PNG.len());
        http.assert_sent_count(1);

        let id = item["id"].as_i64().unwrap();
        let file = app
            .get(format!("/admin/api/media/{id}/download"))
            .acting_as(&admin())
            .await;
        file.assert_ok();
        assert_eq!(file.text(), String::from_utf8_lossy(PNG));
    })
    .await;
}

#[tokio::test]
async fn an_import_is_refused_before_anything_is_stored() {
    let app = app(PanelConfig::new("admin", "/admin")
        .media_max_size(8)
        .media_import_hosts(["93.184.216.34", "*.example.com"]));
    app.scope(async || {
        let http = client::fake()
            .with(
                "93.184.216.34/big.png",
                client::response().body(vec![0u8; 9]),
            )
            .with(
                "93.184.216.34/page.html",
                client::response()
                    .header("content-type", "text/html")
                    .body("<html>"),
            )
            .with("93.184.216.34/missing.png", client::response().status(404))
            .with(
                "93.184.216.34/moved.png",
                client::response()
                    .status(302)
                    .header("location", "http://127.0.0.1/"),
            );

        for (url, message) in [
            (
                "http://127.0.0.1/a.png",
                "The URL is not allowed (blocked for security reasons).",
            ),
            (
                "http://169.254.169.254/latest",
                "The URL is not allowed (blocked for security reasons).",
            ),
            (
                "http://1.1.1.1/a.png",
                "The URL is not allowed (blocked for security reasons).",
            ),
            (
                "http://93.184.216.34/big.png",
                "The file exceeds the maximum allowed size.",
            ),
            (
                "http://93.184.216.34/page.html",
                "This file type is not allowed.",
            ),
            (
                "http://93.184.216.34/missing.png",
                "Could not download the file from the given URL.",
            ),
            (
                "http://93.184.216.34/moved.png",
                "Could not download the file from the given URL.",
            ),
        ] {
            let res = app
                .post("/admin/api/media/import-url")
                .acting_as(&admin())
                .json(json!({ "url": url }))
                .await;
            res.assert_status(422);
            assert_eq!(res.json()["message"], message, "{url}");
        }
        // Blocked hosts never reach the network.
        http.assert_sent_count(4);

        let list = app.get("/admin/api/media").acting_as(&admin()).await;
        assert_eq!(list.json()["total"], 0);
    })
    .await;
}

#[tokio::test]
async fn folders_follow_php_listing_moves_and_deletes() {
    let app = app(PanelConfig::new("admin", "/admin"));
    let post = |body: serde_json::Value| {
        app.post("/admin/api/media/folders")
            .acting_as(&admin())
            .json(body)
    };
    let blog = post(json!({ "name": "Blog" })).await;
    blog.assert_status(201);
    let blog = blog.json()["id"].as_i64().unwrap();
    let year = post(json!({ "name": "2026", "parentId": blog }))
        .await
        .json()["id"]
        .as_i64()
        .unwrap();

    let from_form = post(json!({ "name": "Drafts", "parentId": blog.to_string() })).await;
    from_form.assert_status(201);
    assert_eq!(
        from_form.json()["parentId"],
        blog,
        "a numeric string is the id"
    );
    let drafts = from_form.json()["id"].as_i64().unwrap();
    app.patch(format!("/admin/api/media/folders/{drafts}"))
        .acting_as(&admin())
        .json(json!({ "parentId": null }))
        .await
        .assert_ok();

    let nameless = post(json!({})).await;
    nameless.assert_status(422);
    assert_eq!(
        nameless.json()["errors"]["name"][0],
        "The name field is required."
    );
    post(json!({ "name": "X", "parentId": 999 }))
        .await
        .assert_status(422);

    // Every folder, not only the root's: the client builds the tree from them.
    let all = app
        .get("/admin/api/media/folders")
        .acting_as(&admin())
        .await;
    assert_eq!(
        all.json(),
        json!([
            { "id": year, "name": "2026", "parentId": blog },
            { "id": blog, "name": "Blog", "parentId": null },
            { "id": drafts, "name": "Drafts", "parentId": null },
        ])
    );

    let cycle = app
        .patch(format!("/admin/api/media/folders/{blog}"))
        .acting_as(&admin())
        .json(json!({ "parentId": year }))
        .await;
    cycle.assert_status(422);
    assert_eq!(
        cycle.json()["errors"]["parentId"][0],
        "The folder cannot be moved into itself or one of its subfolders."
    );

    let refused = app
        .delete(format!("/admin/api/media/folders/{blog}"))
        .acting_as(&admin())
        .await;
    refused.assert_status(409);
    assert_eq!(refused.json()["message"], "The folder is not empty.");

    let moved = app
        .patch(format!("/admin/api/media/folders/{year}"))
        .acting_as(&admin())
        .json(json!({ "parentId": null, "name": "Archive" }))
        .await;
    moved.assert_ok();
    assert_eq!(
        moved.json(),
        json!({ "id": year, "name": "Archive", "parentId": null })
    );
    app.delete(format!("/admin/api/media/folders/{blog}"))
        .acting_as(&admin())
        .await
        .assert_status(204);
    app.delete(format!("/admin/api/media/folders/{blog}"))
        .acting_as(&admin())
        .await
        .assert_status(404);
}

#[tokio::test]
async fn an_item_update_is_validated_like_php() {
    let app = app(PanelConfig::new("admin", "/admin"));
    let up = app
        .post("/admin/api/media/upload")
        .acting_as(&admin())
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(PNG.to_vec(), "a.png"))
        .await;
    up.assert_status(201);
    let id = up.json()["id"].as_i64().unwrap();

    let patch = |body: serde_json::Value| {
        app.patch(format!("/admin/api/media/{id}"))
            .acting_as(&admin())
            .json(body)
    };
    let invalid = patch(json!({
        "name": "x".repeat(256),
        "tags": (0..31).map(|i| i.to_string()).collect::<Vec<_>>(),
        "folderId": 999,
    }))
    .await;
    invalid.assert_status(422);
    let errors = &invalid.json()["errors"];
    assert!(
        errors["name"].is_array() && errors["tags"].is_array(),
        "{errors}"
    );

    let updated = patch(json!({ "alt": "A cat", "tags": ["cat"], "description": null })).await;
    updated.assert_ok();
    let item = updated.json();
    assert_eq!(
        (
            item["name"].clone(),
            item["alt"].clone(),
            item["tags"].clone()
        ),
        (json!("a.png"), json!("A cat"), json!(["cat"]))
    );
    patch(json!({ "alt": null })).await.assert_ok();
    assert_eq!(
        app.get(format!("/admin/api/media/{id}"))
            .acting_as(&admin())
            .await
            .json()["alt"],
        json!(null)
    );

    app.post("/admin/api/media/upload")
        .acting_as(&admin())
        .header("accept", "application/json")
        .form([("folderId", "999")])
        .attach("file", Attachment::from_data(PNG.to_vec(), "b.png"))
        .await
        .assert_status(422);
    app.patch("/admin/api/media/999")
        .acting_as(&admin())
        .json(json!({ "alt": "x" }))
        .await
        .assert_status(404);
}

#[tokio::test]
async fn an_svg_is_stored_sanitized_and_a_broken_one_is_refused() {
    let app = app(PanelConfig::new("admin", "/admin"));
    let up = app
        .post("/admin/api/media/upload")
        .acting_as(&admin())
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(
                br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script><circle r="2"/></svg>"#.to_vec(),
                "logo.svg",
            ),
        )
        .await;
    up.assert_status(201);
    assert_eq!(up.json()["mime"], "image/svg+xml");
    let id = up.json()["id"].as_i64().unwrap();
    let file = app
        .get(format!("/admin/api/media/{id}/download"))
        .acting_as(&admin())
        .await;
    assert_eq!(
        file.text(),
        r#"<svg xmlns="http://www.w3.org/2000/svg"><circle r="2"/></svg>"#
    );

    let broken = app
        .post("/admin/api/media/upload")
        .acting_as(&admin())
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(b"<svg><g></svg>".to_vec(), "a.svg"),
        )
        .await;
    broken.assert_status(422);
    assert_eq!(
        broken.json()["message"],
        "This file is corrupted or is not a valid SVG."
    );

    let images_only = support::app([TabletopAdmin::in_memory(
        PanelConfig::new("admin", "/admin").media_accept(["image/png"]),
    )]);
    images_only
        .post("/admin/api/media/upload")
        .acting_as(&admin())
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(b"<svg/>".to_vec(), "a.svg"))
        .await
        .assert_status(422);
}
