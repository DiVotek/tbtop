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
