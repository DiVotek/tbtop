//! Boots the application on an in-memory SQLite database, migrates and seeds it, signs in
//! as the seeded admin, then opens every page and exercises a table, a form and the
//! async option and live-region endpoints.

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

const PAGES: [&str; 12] = [
    "/admin",
    "/admin/posts",
    "/admin/posts/new",
    "/admin/posts/1/edit",
    "/admin/posts/1",
    "/admin/brands",
    "/admin/relation-demo",
    "/admin/dependent-fields-demo",
    "/admin/live-region-demo",
    "/admin/upload-demo",
    "/admin/settings",
    "/admin/profile",
];

/// Signs in through the login form; the response carries the session cookie.
async fn sign_in(app: &Application) -> TestResponse {
    let signed_in = app
        .post("/admin/login/forms/login")
        .header("x-inertia", "true")
        .json(json!({ "email": "admin@admin.com", "password": "password" }))
        .await;
    signed_in
        .assert_status(303)
        .assert_header("location", "/admin");
    signed_in
}

#[laravel::test]
async fn a_guest_is_sent_to_the_login_page(app: Application) {
    app.get("/admin")
        .await
        .assert_status(302)
        .assert_header("location", "/admin/login");
    app.get("/admin/login").await.assert_ok();
}

#[laravel::test]
async fn the_seeded_admin_opens_every_page(app: Application) {
    app.seed(app::seeders::database).await;
    let session = sign_in(&app).await;

    for path in PAGES {
        let page = app.get(path).with_cookies_from(&session).await;
        assert_eq!(page.status(), 200, "{path}: {}", page.text());
        page.assert_inertia()
            .equals("tbtop.user.email", "admin@admin.com");
    }
    // The posts nav item counts the seeded drafts in the database.
    let dashboard = app.get("/admin").with_cookies_from(&session).await;
    let page = dashboard.assert_inertia();
    let posts = page
        .prop("navigation")
        .and_then(|items| items.as_array())
        .and_then(|items| items.iter().find(|item| item["label"] == "Posts"))
        .cloned()
        .expect("posts nav item");
    assert!(
        posts["badge"]
            .as_str()
            .is_some_and(|n| n.parse::<u64>().is_ok_and(|n| n > 0))
    );
    assert_eq!(posts["badgeColor"], "warning");
    app.get("/admin/posts/999/edit")
        .with_cookies_from(&session)
        .await
        .assert_status(404);
}

#[laravel::test]
async fn the_posts_table_reads_the_database(app: Application) {
    app.seed(app::seeders::database).await;
    let session = sign_in(&app).await;

    let table = app
        .get("/admin/posts/tables/posts?filters%5Bstatus%5D%5B%5D=published&perPage=50")
        .with_cookies_from(&session)
        .await;
    table.assert_ok();
    let rows = table.json()["data"]["data"].clone();
    let rows = rows.as_array().expect("rows");
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|row| row["status"] == "published"));
    // The author column reads `users.name` through `Post::author`, and only that.
    assert!(rows.iter().all(|row| row["author.name"] == "Admin"));
    assert!(!table.text().contains("password"));

    let sorted = app
        .get("/admin/posts/tables/posts?sort=author.name&dir=desc&search=admin")
        .with_cookies_from(&session)
        .await;
    sorted.assert_ok();
    let total = sorted.json()["data"]["total"].as_u64().expect("total");
    assert!(total > 0, "searching the author's name finds the posts");

    let users = app
        .get("/admin/posts/tables/users")
        .with_cookies_from(&session)
        .await;
    users.assert_ok();
    assert!(users.json()["data"]["data"][0].get("password").is_none());
}

#[laravel::test]
async fn the_post_form_creates_a_post_through_the_model(app: Application) {
    app.seed(app::seeders::database).await;
    let session = sign_in(&app).await;

    let created = app
        .post("/admin/posts/new/forms/post")
        .header("x-inertia", "true")
        .with_cookies_from(&session)
        .json(json!({
            "title": "Smoke test",
            "intro": "",
            "slug": "smoke-test",
            "body": null,
            "status": "draft",
            "published": false,
            "published_at": "",
            "views": 3,
            "author_id": "1",
            "sections": [],
            "color": null,
        }))
        .await;
    assert_eq!(created.status(), 303, "{}", created.text());
    app.assert_database_has(
        "posts",
        json!({ "slug": "smoke-test", "views": 3, "author_id": 1, "status": "draft" }),
    )
    .await;

    let duplicate = app
        .post("/admin/posts/new/forms/post")
        .header("accept", "application/json")
        .with_cookies_from(&session)
        .json(json!({ "title": "Again", "slug": "smoke-test", "status": "draft", "views": 0 }))
        .await;
    duplicate.assert_status(422);
}

#[laravel::test]
async fn dependent_options_and_the_live_region_query_the_models(app: Application) {
    app.seed(app::seeders::database).await;
    let session = sign_in(&app).await;

    let countries = app
        .post("/admin/dependent-fields-demo/relation-search/country_id")
        .with_cookies_from(&session)
        .json(json!({ "search": "", "deps": {} }))
        .await;
    assert_eq!(countries.status(), 200, "{}", countries.text());
    let country = countries.json()["options"][0]["value"].clone();

    let cities = app
        .post("/admin/dependent-fields-demo/relation-search/city_id")
        .with_cookies_from(&session)
        .json(json!({ "search": "", "deps": { "country_id": country } }))
        .await;
    assert_eq!(cities.status(), 200, "{}", cities.text());
    assert!(
        !cities.json()["options"]
            .as_array()
            .expect("options")
            .is_empty()
    );

    let city = app
        .post("/admin/dependent-fields-demo/relation-create/city_id")
        .with_cookies_from(&session)
        .json(json!({ "name": "Odesa", "deps": { "country_id": country } }))
        .await;
    assert_eq!(city.status(), 200, "{}", city.text());
    app.assert_database_has("cities", json!({ "name": "Odesa", "country_id": country }))
        .await;
    app.post("/admin/dependent-fields-demo/relation-create/city_id")
        .with_cookies_from(&session)
        .json(json!({ "name": "Nowhere", "deps": {} }))
        .await
        .assert_status(422);

    let author = app
        .post("/admin/posts/new/relation-create/author_id")
        .with_cookies_from(&session)
        .json(json!({ "name": "New Author" }))
        .await;
    assert_eq!(author.status(), 200, "{}", author.text());
    assert_eq!(author.json()["label"], "New Author");

    let card = app
        .post("/admin/live-region-demo/live-region/userCard")
        .with_cookies_from(&session)
        .json(json!({ "deps": { "user_id": 1 } }))
        .await;
    assert_eq!(card.status(), 200, "{}", card.text());
    assert!(card.text().contains("admin@admin.com"), "{}", card.text());
}

#[laravel::test]
async fn the_profile_refuses_an_email_another_user_has(app: Application) {
    app.seed(app::seeders::database).await;
    let session = sign_in(&app).await;
    let taken: String = laravel::db::table("users")
        .filter(laravel::db::col("email").ne("admin@admin.com"))
        .value("email")
        .await
        .expect("query")
        .expect("a seeded user besides the admin");

    let refused = app
        .post("/admin/profile/forms/profile")
        .header("accept", "application/json")
        .with_cookies_from(&session)
        .json(json!({ "name": "Admin", "email": taken.to_uppercase() }))
        .await;
    refused.assert_status(422);
    assert!(
        refused.text().contains("already been taken"),
        "{}",
        refused.text()
    );

    let saved = app
        .post("/admin/profile/forms/profile")
        .header("accept", "application/json")
        .with_cookies_from(&session)
        .json(json!({ "name": "Admin", "email": "admin@admin.com" }))
        .await;
    assert!(saved.status().as_u16() < 400, "{}", saved.text());
}

#[laravel::test]
async fn the_mcp_server_answers_only_an_agent_with_the_token(app: Application) {
    // `MCP_TOKEN` is unset in tests: no bearer token gets in.
    let ping = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });
    let refused = app
        .post("/api/admin/mcp")
        .header("authorization", "Bearer guess")
        .json(ping)
        .await;
    refused.assert_status(401);
    assert_eq!(refused.json()["error"]["message"], "Unauthenticated.");
}

#[laravel::test]
async fn the_post_form_refuses_a_status_the_published_toggle_contradicts(app: Application) {
    app.seed(app::seeders::database).await;
    let session = sign_in(&app).await;

    let refused = app
        .post("/admin/posts/new/forms/post")
        .header("accept", "application/json")
        .with_cookies_from(&session)
        .json(json!({
            "title": "Mismatch", "slug": "mismatch", "status": "published",
            "published": false, "views": 0,
        }))
        .await;
    refused.assert_status(422);
    assert!(
        refused.text().contains("must match the status"),
        "{}",
        refused.text()
    );
}
