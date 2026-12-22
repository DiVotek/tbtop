//! The panel inside a real Laravel for Rust application: the `web` stack (session, CSRF),
//! the host's session guard, and session flash.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use laravel::auth::{Authenticatable, RememberToken, UserProvider};
use laravel::hash::{self, PasswordHash};
use laravel::testing::prelude::*;
use serde_json::json;
use tbtop_admin::auth::{current_auth, current_client_ip, current_session, intended_or};
use tbtop_admin::prelude::{
    AdminError, AuthUser, Effects, FormSubmitCtx, LoginPage, Node, Page, PanelConfig, PanelGate,
    ProfilePage, S, TabletopAdmin, TabletopServiceProvider, ValidationErrors,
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

/// The profile page's password form, through the session guard.
async fn change_password(ctx: FormSubmitCtx) -> Result<Effects, AdminError> {
    let auth = current_auth().ok_or_else(|| AdminError::internal_message("no guard"))?;
    let field = |name: &str| ctx.data[name].as_str().unwrap_or_default().to_string();
    if !auth.check_password(&field("current_password")).await? {
        return Err(AdminError::Validation(ValidationErrors::from([(
            "current_password".to_string(),
            vec!["The password is incorrect.".to_string()],
        )])));
    }
    auth.update_password(&field("password")).await?;
    Ok(Effects::new().notify("Password updated."))
}

/// A host route added with `TabletopAdmin::routes`: the signed-in user's email.
async fn whoami() -> laravel::Result<laravel::http::Response> {
    use laravel::http::{IntoResponse, Json};
    let user = current_auth().expect("panel guard").user().await?;
    Ok(Json(json!({ "email": user.map(|u| u.email) })).into_response())
}

/// A host's own sign-in page, not the package's LoginPage: any form handler signs in
/// through the request's guard, as PHP's `$ctx->request` lets a custom page do.
struct CustomSignIn;

#[async_trait]
impl Page for CustomSignIn {
    fn path(&self) -> &str {
        "enter"
    }

    fn title(&self) -> &str {
        "Enter"
    }

    fn layout(&self) -> &str {
        "center"
    }

    fn in_nav(&self) -> bool {
        false
    }

    fn is_public(&self) -> bool {
        true
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let form = s
            .form(
                "enter",
                (
                    s.text("email").label("Email").required(),
                    s.password("password").label("Password").required(),
                ),
            )
            .on_submit(custom_sign_in);
        Ok(s.stack((form,)))
    }
}

async fn custom_sign_in(ctx: FormSubmitCtx) -> Result<Effects, AdminError> {
    let auth = current_auth().ok_or_else(|| AdminError::internal_message("no guard"))?;
    if current_session().is_none() || current_client_ip().is_none() {
        return Err(AdminError::internal_message("no session or client ip"));
    }
    let field = |name: &str| ctx.data[name].as_str().unwrap_or_default().to_string();
    if auth
        .attempt(&field("email"), &field("password"), false)
        .await?
        .is_none()
    {
        return Err(AdminError::Validation(ValidationErrors::from([(
            "email".to_string(),
            vec!["Nope.".to_string()],
        )])));
    }
    Ok(Effects::new().redirect(intended_or("/admin/dash".into())))
}

/// Whether the gate lets the customer in, as if an admin granted them access. Only the
/// gate test touches the customer.
static CUSTOMER_GRANTED: AtomicBool = AtomicBool::new(false);

/// The panel's gate: only `@admin.com` addresses may use it, and the customer while
/// [`CUSTOMER_GRANTED`].
struct AdminsOnly;

#[async_trait]
impl PanelGate for AdminsOnly {
    async fn allows(&self, user: &AuthUser) -> Result<bool, AdminError> {
        let customer =
            user.email == "customer@example.com" && CUSTOMER_GRANTED.load(Ordering::SeqCst);
        Ok(customer || user.email.ends_with("@admin.com"))
    }
}

async fn app() -> laravel::Application {
    let users = Arc::new(Users::default());
    let seeded = Arc::clone(&users);

    let admin = TabletopAdmin::in_memory(
        // The requests below send `X-Inertia-Version: 1`.
        PanelConfig::new("admin", "/admin")
            .require_auth("/admin/login")
            .inertia_version("1"),
    )
    .page(Dashboard)
    .page(LoginPage::new().redirect_to("/admin/dash"))
    .page(CustomSignIn)
    .page(ProfilePage::new(|_| async { Ok(Effects::new()) }).on_update_password(change_password))
    .routes(|route| {
        route.post("/whoami", whoami);
    })
    .gate(AdminsOnly);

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
        let customer = password.clone();
        seeded.all().push(User {
            id: 1,
            name: "Admin".into(),
            email: "admin@admin.com".into(),
            password: Some(password),
            remember_token: None,
        });
        seeded.all().push(User {
            id: 2,
            name: "Customer".into(),
            email: "customer@example.com".into(),
            password: Some(customer),
            remember_token: None,
        });
    })
    .await;
    app
}

#[tokio::test]
async fn state_changing_panel_requests_need_a_csrf_token() {
    let app = app().await;

    // A cross-site POST without a token is refused before it reaches the panel (laravel-rust
    // 0.3 answers 403 with `X-CSRF-Error`, no longer 419).
    app.post("/admin/locale")
        .header("sec-fetch-site", "cross-site")
        .json(json!({ "locale": "en" }))
        .await
        .assert_status(403)
        .assert_header("x-csrf-error", "token-mismatch");
    app.post("/admin/login/forms/login")
        .header("sec-fetch-site", "cross-site")
        .json(json!({ "email": "admin@admin.com", "password": "password" }))
        .await
        .assert_status(403)
        .assert_header("x-csrf-error", "token-mismatch");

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

#[tokio::test]
async fn the_guard_checks_and_changes_the_password_keeping_the_session() {
    let app = app().await;
    let signed_in = app
        .post("/admin/login/forms/login")
        .json(json!({ "email": "admin@admin.com", "password": "password" }))
        .await;
    let change = |current: &str| {
        json!({
            "current_password": current,
            "password": "new-password",
            "password_confirmation": "new-password",
        })
    };

    let wrong = app
        .post("/admin/profile/forms/password")
        .header("accept", "application/json")
        .with_cookies_from(&signed_in)
        .json(change("nope"))
        .await;
    wrong.assert_status(422);

    let changed = app
        .post("/admin/profile/forms/password")
        .header("accept", "application/json")
        .with_cookies_from(&signed_in)
        .json(change("password"))
        .await;
    changed.assert_ok();
    // This session stays signed in.
    app.get("/admin/dash")
        .with_cookies_from(&changed)
        .await
        .assert_ok();

    // The new password signs in, the old one no longer does.
    app.post("/admin/login/forms/login")
        .header("accept", "application/json")
        .json(json!({ "email": "admin@admin.com", "password": "password" }))
        .await
        .assert_status(422);
    app.post("/admin/login/forms/login")
        .header("accept", "application/json")
        .json(json!({ "email": "admin@admin.com", "password": "new-password" }))
        .await
        .assert_successful();
}

#[tokio::test]
async fn a_host_route_sits_under_the_prefix_behind_the_sign_in() {
    let app = app().await;

    app.post("/admin/whoami")
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_status(401);

    let signed_in = app
        .post("/admin/login/forms/login")
        .header("x-inertia", "true")
        .header("x-inertia-version", "1")
        .json(json!({ "email": "admin@admin.com", "password": "password" }))
        .await;
    let res = app
        .post("/admin/whoami")
        .header("accept", "application/json")
        .with_cookies_from(&signed_in)
        .json(json!({}))
        .await;
    res.assert_ok();
    assert_eq!(res.json()["email"], "admin@admin.com");
}

#[tokio::test]
async fn the_gate_refuses_sign_in_and_answers_403_to_a_session_it_no_longer_allows() {
    let app = app().await;
    let sign_in = || {
        app.post("/admin/login/forms/login")
            .header("x-inertia", "true")
            .header("x-inertia-version", "1")
            .header("referer", "/admin/login")
            .json(json!({ "email": "customer@example.com", "password": "password" }))
    };

    // Refused at sign-in: the same answer as a wrong password, and no session.
    let refused = sign_in().await;
    refused
        .assert_status(303)
        .assert_header("location", "/admin/login");
    let back = app
        .get("/admin/login")
        .header("x-inertia", "true")
        .header("x-inertia-version", "1")
        .with_cookies_from(&refused)
        .await;
    assert_eq!(
        back.json()["props"]["errors"]["email"],
        "These credentials do not match our records."
    );
    app.get("/admin/dash")
        .with_cookies_from(&refused)
        .await
        .assert_status(302)
        .assert_header("location", "/admin/login");

    // Signed in while granted, then revoked: every panel route but the public pages is 403.
    CUSTOMER_GRANTED.store(true, Ordering::SeqCst);
    let signed_in = sign_in().await;
    CUSTOMER_GRANTED.store(false, Ordering::SeqCst);
    signed_in
        .assert_status(303)
        .assert_header("location", "/admin/dash");
    app.get("/admin/dash")
        .with_cookies_from(&signed_in)
        .await
        .assert_status(403);
    app.post("/admin/whoami")
        .with_cookies_from(&signed_in)
        .await
        .assert_status(403);
    app.get("/admin/api/notifications")
        .with_cookies_from(&signed_in)
        .await
        .assert_status(403);
    app.get("/admin/login")
        .with_cookies_from(&signed_in)
        .await
        .assert_ok();
}

#[tokio::test]
async fn sign_in_is_throttled_per_email_and_ip_after_five_failures_a_minute() {
    let app = app().await;
    let attempt = |email: &'static str, password: &'static str, ip: [u8; 4]| {
        app.post("/admin/login/forms/login")
            .header("x-inertia", "true")
            .header("x-inertia-version", "1")
            .header("referer", "/admin/login")
            .with_ip(ip)
            .json(json!({ "email": email, "password": password }))
    };
    let email_error = |res: &laravel::testing::TestResponse| {
        let back = app
            .get("/admin/login")
            .header("x-inertia", "true")
            .header("x-inertia-version", "1")
            .with_cookies_from(res);
        async move { back.await.json()["props"]["errors"]["email"].clone() }
    };
    let home = [127, 0, 0, 1];

    // A success clears the count: four failures, a sign-in, then five more failures still answer
    // "do not match".
    for _ in 0..4 {
        attempt("admin@admin.com", "wrong", home).await;
    }
    attempt("admin@admin.com", "password", home)
        .await
        .assert_header("location", "/admin/dash");
    for _ in 0..5 {
        // Case and surrounding spaces don't make a new key.
        let failed = attempt(" Admin@Admin.com ", "wrong", home).await;
        assert_eq!(
            email_error(&failed).await,
            "These credentials do not match our records."
        );
    }

    // The sixth is refused before the password is checked, even the right one, with the wait.
    let locked = attempt("admin@admin.com", "password", home).await;
    locked.assert_header("location", "/admin/login");
    let message = email_error(&locked).await;
    let message = message.as_str().unwrap();
    assert!(
        message.starts_with("Too many login attempts. Please try again in ")
            && message.ends_with(" seconds."),
        "{message}"
    );
    app.get("/admin/dash")
        .with_cookies_from(&locked)
        .await
        .assert_header("location", "/admin/login");

    // The key is email + IP: another address, or another email, still gets its tries.
    attempt("admin@admin.com", "password", [203, 0, 113, 7])
        .await
        .assert_header("location", "/admin/dash");
    let other = attempt("nobody@admin.com", "wrong", home).await;
    assert_eq!(
        email_error(&other).await,
        "These credentials do not match our records."
    );

    // A user the gate refuses spends an attempt each time, right password or not.
    for _ in 0..5 {
        attempt("customer@example.com", "password", home).await;
    }
    let refused = attempt("customer@example.com", "password", home).await;
    let message = email_error(&refused).await;
    assert!(
        message
            .as_str()
            .unwrap()
            .starts_with("Too many login attempts"),
        "{message}"
    );

    // The bucket refills: a minute later the right password signs in again.
    app.travel(1.minutes());
    attempt("admin@admin.com", "password", home)
        .await
        .assert_header("location", "/admin/dash");
}

#[tokio::test]
async fn a_guest_signs_in_back_to_the_page_they_opened() {
    let app = app().await;

    let turned_away = app.get("/admin/dash?tab=2").await;
    turned_away
        .assert_status(302)
        .assert_header("location", "/admin/login");
    // A JSON fetch turned away after it does not replace the page to return to.
    app.get("/admin/dash?fetch=1")
        .header("accept", "application/json")
        .with_cookies_from(&turned_away)
        .await;
    let signed_in = app
        .post("/admin/login/forms/login")
        .header("x-inertia", "true")
        .header("x-inertia-version", "1")
        .with_cookies_from(&turned_away)
        .json(json!({ "email": "admin@admin.com", "password": "password" }))
        .await;
    signed_in
        .assert_status(303)
        .assert_header("location", "/admin/dash?tab=2");

    // Without a page to return to, the sign-in goes to its redirect_to.
    let fresh = app
        .post("/admin/login/forms/login")
        .header("x-inertia", "true")
        .header("x-inertia-version", "1")
        .json(json!({ "email": "admin@admin.com", "password": "password" }))
        .await;
    fresh
        .assert_status(303)
        .assert_header("location", "/admin/dash");
}

#[tokio::test]
async fn a_host_form_signs_in_through_the_request_guard() {
    let app = app().await;

    let turned_away = app.get("/admin/dash?tab=3").await;
    app.get("/admin/enter")
        .with_cookies_from(&turned_away)
        .await
        .assert_status(200);

    let wrong = app
        .post("/admin/enter/forms/enter")
        .header("x-inertia", "true")
        .header("x-inertia-version", "1")
        .with_cookies_from(&turned_away)
        .json(json!({ "email": "admin@admin.com", "password": "wrong" }))
        .await;
    // A wrong password goes back to the form with the error flashed.
    wrong.assert_status(303);

    let signed_in = app
        .post("/admin/enter/forms/enter")
        .header("x-inertia", "true")
        .header("x-inertia-version", "1")
        .with_cookies_from(&turned_away)
        .json(json!({ "email": "admin@admin.com", "password": "password" }))
        .await;
    signed_in
        .assert_status(303)
        .assert_header("location", "/admin/dash?tab=3");
    app.get("/admin/dash")
        .with_cookies_from(&signed_in)
        .await
        .assert_status(200);
}
