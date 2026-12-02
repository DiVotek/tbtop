//! The panel inside a real Laravel for Rust application: the `web` stack (session, CSRF),
//! the host's session guard, and session flash.

use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use laravel::auth::{Authenticatable, RememberToken, UserProvider};
use laravel::hash::{self, PasswordHash};
use laravel::testing::prelude::*;
use serde_json::json;
use tbtop_admin::prelude::{
    AdminError, AuthUser, Effects, FormSubmitCtx, LoginPage, Node, Page, PanelConfig, S,
    TabletopAdmin, TabletopServiceProvider,
};

#[derive(Clone, Debug, Authenticatable)]
struct User {
    id: u64,
    name: String,
    email: String,
    password: Option<PasswordHash>,
    remember_token: Option<RememberToken>,
}

#[derive(Default)]
struct Users(Mutex<Vec<User>>);

impl Users {
    fn all(&self) -> std::sync::MutexGuard<'_, Vec<User>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl UserProvider for Users {
    type User = User;

    async fn find(&self, id: &u64) -> laravel::Result<Option<User>> {
        Ok(self.all().iter().find(|u| u.id == *id).cloned())
    }

    async fn find_for_login(&self, email: &str) -> laravel::Result<Option<User>> {
        Ok(self.all().iter().find(|u| u.email == email).cloned())
    }

    async fn update_password(&self, user: &User, password: &PasswordHash) -> laravel::Result<()> {
        for u in self.all().iter_mut().filter(|u| u.id == user.id) {
            u.password = Some(password.clone());
        }
        Ok(())
    }

    async fn update_remember_token(&self, user: &User, token: &str) -> laravel::Result<()> {
        for u in self.all().iter_mut().filter(|u| u.id == user.id) {
            u.remember_token = Some(token.into());
        }
        Ok(())
    }
}

struct Dashboard;

#[async_trait]
impl Page for Dashboard {
    fn path(&self) -> &str {
        "dash"
    }

    fn title(&self) -> &str {
        "Dashboard"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let form = s
            .form("note", (s.text("title").label("Title").required(),))
            .on_submit(|_: FormSubmitCtx| async { Ok(Effects::new().notify("Saved.")) });
        Ok(s.stack((s.heading("Dashboard"), form)))
    }
}

async fn app() -> laravel::Application {
    let users = Arc::new(Users::default());
    let seeded = Arc::clone(&users);

    let admin =
        TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin").require_auth("/admin/login"))
            .page(Dashboard)
            .page(LoginPage::new().redirect_to("/admin/dash"));

    let app = laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_services(move |app| {
            app.instance_as(users);
        })
        .with_auth(|auth, _| {
            auth.session::<Users>();
        })
        .with_providers(move |providers| {
            providers.add(
                TabletopServiceProvider::new(admin)
                    .auth(|u: &User| AuthUser::new(u.id.to_string(), &u.name, &u.email)),
            );
        })
        .create();
    app.scope(async || {
        let password = hash::make("password").await.unwrap();
        seeded.all().push(User {
            id: 1,
            name: "Admin".into(),
            email: "admin@admin.com".into(),
            password: Some(password),
            remember_token: None,
        });
    })
    .await;
    app
}

#[tokio::test]
async fn state_changing_panel_requests_need_a_csrf_token() {
    let app = app().await;

    // A cross-site POST without a token is refused before it reaches the panel.
    app.post("/admin/locale")
        .header("sec-fetch-site", "cross-site")
        .json(json!({ "locale": "en" }))
        .await
        .assert_status(419);
    app.post("/admin/login/forms/login")
        .header("sec-fetch-site", "cross-site")
        .json(json!({ "email": "admin@admin.com", "password": "password" }))
        .await
        .assert_status(419);

    // With the session's token (what the client echoes from the XSRF-TOKEN cookie) it passes.
    let page = app.get("/admin/login").await;
    let token = page
        .cookie("XSRF-TOKEN")
        .expect("the web stack issues XSRF-TOKEN");
    app.post("/admin/locale")
        .header("sec-fetch-site", "cross-site")
        .header("x-csrf-token", &token)
        .with_cookies_from(&page)
        .json(json!({ "locale": "en" }))
        .await
        .assert_status(302);

    // Same-origin requests (what the browser sends on the panel's own pages) pass.
    app.post("/admin/locale")
        .json(json!({ "locale": "en" }))
        .await
        .assert_status(302);
}

#[tokio::test]
async fn the_user_comes_from_the_session_guard_never_a_header() {
    let app = app().await;

    app.get("/admin/dash")
        .header("x-tbtop-user", "Mallory")
        .await
        .assert_status(302)
        .assert_header("location", "/admin/login");
    app.get("/admin/dash")
        .header("accept", "application/json")
        .await
        .assert_status(401);

    let failed = app
        .post("/admin/login/forms/login")
        .header("x-inertia", "true")
        .header("x-inertia-version", "1")
        .header("referer", "/admin/login")
        .json(json!({ "email": "admin@admin.com", "password": "wrong-password" }))
        .await;
    failed
        .assert_status(303)
        .assert_header("location", "/admin/login");
    let back = app
        .get("/admin/login")
        .header("x-inertia", "true")
        .header("x-inertia-version", "1")
        .with_cookies_from(&failed)
        .await;
    assert_eq!(
        back.json()["props"]["errors"]["email"],
        "These credentials do not match our records."
    );

    let signed_in = app
        .post("/admin/login/forms/login")
        .header("x-inertia", "true")
        .header("x-inertia-version", "1")
        .json(json!({ "email": "admin@admin.com", "password": "password" }))
        .await;
    signed_in
        .assert_status(303)
        .assert_header("location", "/admin/dash");

    let dash = app
        .get("/admin/dash")
        .header("x-inertia", "true")
        .header("x-inertia-version", "1")
        .with_cookies_from(&signed_in)
        .await;
    dash.assert_ok();
    assert_eq!(
        dash.json()["props"]["tbtop"]["user"]["email"],
        "admin@admin.com"
    );

    let logged_out = app.post("/admin/logout").with_cookies_from(&dash).await;
    logged_out
        .assert_status(302)
        .assert_header("location", "/admin");
    app.get("/admin/dash")
        .with_cookies_from(&logged_out)
        .await
        .assert_status(302)
        .assert_header("location", "/admin/login");
}

#[tokio::test]
async fn form_effects_are_flashed_through_the_session_once() {
    let app = app().await;
    let signed_in = app
        .post("/admin/login/forms/login")
        .header("x-inertia", "true")
        .header("x-inertia-version", "1")
        .json(json!({ "email": "admin@admin.com", "password": "password" }))
        .await;

    let saved = app
        .post("/admin/dash/forms/note")
        .header("x-inertia", "true")
        .header("x-inertia-version", "1")
        .header("referer", "/admin/dash")
        .with_cookies_from(&signed_in)
        .json(json!({ "title": "Hello" }))
        .await;
    saved.assert_status(303);
    assert!(
        saved.cookie("tbtop_flash").is_none(),
        "no client-side flash cookie"
    );

    let next = app
        .get("/admin/dash")
        .header("x-inertia", "true")
        .header("x-inertia-version", "1")
        .with_cookies_from(&saved)
        .await;
    assert_eq!(next.json()["flash"]["tbtop.effects"][0]["kind"], "notify");

    let again = app
        .get("/admin/dash")
        .header("x-inertia", "true")
        .header("x-inertia-version", "1")
        .with_cookies_from(&next)
        .await;
    assert!(again.json().get("flash").is_none(), "flash is shown once");
}
