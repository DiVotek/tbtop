//! Reusable authentication & profile DSL base pages (mirrors `packages/php/src/Auth/`).
//!
//! Host applications own authentication guards and password/token verification;
//! these pages provide the standard Tabletop auth screens (`layout: "center"` for
//! guest flows, `layout: "admin"` for profile) wired to host callbacks.

use std::future::Future;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use laravel::rate_limit;
use laravel::session::Session;
use serde_json::{Map, Value, json};

use crate::dsl::callback::from_async;
use crate::dsl::{
    AuthUser, Callback, Color, Effects, FormBuilder, FormSubmitCtx, IntoNode, Node, Rule, S,
    TextVariant,
};
use crate::error::AdminError;
use crate::server::admin::INTENDED_SESSION_KEY;
use crate::server::{Page, PanelGate};
use crate::validation::ValidationErrors;

/// An auth page's submit handler (the form data untyped).
pub type AuthSubmitHandler = Callback<FormSubmitCtx, Effects>;

/// The host's authentication guard, as seen by one request.
///
/// The host owns authentication: [`TabletopServiceProvider::auth`](crate::TabletopServiceProvider::auth)
/// adapts Laravel for Rust's session guard (`laravel::auth::Auth<U>`) to this trait, and
/// the panel only ever reads the signed-in user through it — never from a request header.
#[async_trait]
pub trait RequestAuth: Send + Sync {
    /// The signed-in user, or `None` for a guest.
    async fn user(&self) -> Result<Option<AuthUser>, AdminError>;

    /// Checks the credentials and, when they match, signs the user in (new session id).
    /// Returns `None` when they don't match.
    async fn attempt(
        &self,
        login: &str,
        password: &str,
        remember: bool,
    ) -> Result<Option<AuthUser>, AdminError>;

    /// Signs the user out and invalidates the session.
    async fn logout(&self) -> Result<(), AdminError>;

    /// Whether `password` is the signed-in user's password (`false` for a guest).
    async fn check_password(&self, password: &str) -> Result<bool, AdminError> {
        let _ = password;
        Err(AdminError::internal_message(
            "this auth guard cannot check passwords",
        ))
    }

    /// Hashes and stores the signed-in user's new password, keeping this session signed in
    /// and signing the user's other sessions out.
    async fn update_password(&self, password: &str) -> Result<(), AdminError> {
        let _ = password;
        Err(AdminError::internal_message(
            "this auth guard cannot change passwords",
        ))
    }
}

tokio::task_local! {
    static CURRENT_AUTH: Arc<dyn RequestAuth>;
    static CURRENT_GATE: Option<Arc<dyn PanelGate>>;
    static CURRENT_CLIENT_IP: IpAddr;
    static CURRENT_SESSION: Option<Session>;
}

/// The request's guard, while a panel request is being handled; `None` outside one or
/// when the host registered no guard.
///
/// Form and action handlers (e.g. a custom sign-in page) use it to sign users in or out.
pub fn current_auth() -> Option<Arc<dyn RequestAuth>> {
    CURRENT_AUTH.try_with(Arc::clone).ok()
}

/// Runs `fut` with `auth` as the [`current_auth`] guard, `gate` as the panel's gate,
/// `client_ip` as the address sign-in attempts are throttled by and the request's `session`.
pub(crate) async fn with_auth<F: Future>(
    auth: Option<Arc<dyn RequestAuth>>,
    gate: Option<Arc<dyn PanelGate>>,
    client_ip: IpAddr,
    session: Option<Session>,
    fut: F,
) -> F::Output {
    let fut = CURRENT_SESSION.scope(
        session,
        CURRENT_CLIENT_IP.scope(client_ip, CURRENT_GATE.scope(gate, fut)),
    );
    match auth {
        Some(auth) => CURRENT_AUTH.scope(auth, fut).await,
        None => fut.await,
    }
}

/// Whether the panel's [gate](crate::TabletopAdmin::gate) lets `user` in (`true` without one).
async fn gate_allows(user: &AuthUser) -> Result<bool, AdminError> {
    match CURRENT_GATE.try_with(Clone::clone).ok().flatten() {
        Some(gate) => gate.allows(user).await,
        None => Ok(true),
    }
}

/// The request's session, while a panel request is being handled; `None` outside one or
/// on a route without a session. PHP's `$ctx->request->session()`: a custom sign-in form
/// reads or writes session state through it.
pub fn current_session() -> Option<Session> {
    CURRENT_SESSION.try_with(Clone::clone).ok().flatten()
}

/// The client's address (behind trusted proxies, the one they report), while a panel
/// request is being handled; `None` outside one. PHP's `$ctx->request->ip()`: a custom
/// sign-in form throttles by it.
pub fn current_client_ip() -> Option<IpAddr> {
    CURRENT_CLIENT_IP.try_with(|ip| *ip).ok()
}

/// The page the panel sent the guest away from (taken out of the session), else `fallback`.
/// A custom sign-in form redirects there once [`RequestAuth::attempt`] succeeds.
pub fn intended_or(fallback: String) -> String {
    CURRENT_SESSION
        .try_with(|session| {
            session
                .as_ref()
                .and_then(|s| s.pull::<String>(INTENDED_SESSION_KEY))
        })
        .ok()
        .flatten()
        .unwrap_or(fallback)
}

const FAILED_LOGIN: &str = "These credentials do not match our records.";

/// The client's address (behind trusted proxies, the one they report), set for every panel
/// request. Outside one there is no address to throttle by, so sign-in fails closed rather
/// than sharing one bucket.
fn client_ip() -> Result<IpAddr, AdminError> {
    CURRENT_CLIENT_IP
        .try_with(|ip| *ip)
        .map_err(|_| AdminError::internal_message("LoginPage signs in only within a panel request"))
}

fn email_error(message: String) -> AdminError {
    AdminError::Validation(ValidationErrors::from([(
        "email".to_string(),
        vec![message],
    )]))
}

/// The answer once a sign-in key is out of attempts, in whole seconds (at least one).
fn throttled(error: &rate_limit::TooManyAttempts) -> AdminError {
    let wait: Duration = error.retry_after().into();
    let seconds = wait.as_millis().div_ceil(1_000).max(1);
    email_error(format!(
        "Too many login attempts. Please try again in {seconds} seconds."
    ))
}

/// `Auth::validate`'s own sign-in limit per minute (laravel-rust 0.6+).
const LOGIN_CAP: u32 = 5;

/// The client's network for a throttle key, as laravel-rust counts it: an IPv4 address, or the
/// IPv6 `/64` it belongs to, so one host can't rotate through its own block for more tries.
fn ip_network(ip: IpAddr) -> String {
    match ip.to_canonical() {
        IpAddr::V4(address) => address.to_string(),
        IpAddr::V6(address) => {
            let prefix = u128::from(address) & (u128::MAX << 64);
            format!("{}/64", std::net::Ipv6Addr::from(prefix))
        }
    }
}

/// Email + password sign-in page (`/admin/login`, `layout: "center"`).
///
/// Submitting checks the credentials against the host's guard ([`current_auth`]): a match
/// signs the user in and redirects to [`LoginPage::redirect_to`] (default: the panel home,
/// `/admin`); a mismatch answers a validation error on `email`.
///
/// Failed attempts are throttled per email and client network (an IPv4 address or an IPv6
/// `/64`): after [`LoginPage::max_attempts`] failures a minute (default 5, at most 5) the page
/// answers "Too many login attempts" with the seconds to wait, without checking the password; a successful sign-in
/// clears the count. The counter lives in the app's cache store (`laravel::rate_limit`), so
/// production wants a shared store (database or Redis), not the in-memory one. Behind a
/// reverse proxy, trust it (`trust_proxies`): otherwise every client has the proxy's IP and
/// five wrong passwords lock an email out for everyone.
pub struct LoginPage {
    path: String,
    forgot_password_url: Option<String>,
    redirect_to: String,
    max_attempts: u32,
}

impl Default for LoginPage {
    fn default() -> Self {
        Self::new()
    }
}

impl LoginPage {
    pub fn new() -> Self {
        Self {
            path: "login".into(),
            forgot_password_url: None,
            redirect_to: "/admin".into(),
            max_attempts: 5,
        }
    }

    #[must_use]
    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.path = path.into();
        self
    }

    #[must_use]
    pub fn forgot_password_url(mut self, url: impl Into<String>) -> Self {
        self.forgot_password_url = Some(url.into());
        self
    }

    /// Where a successful sign-in lands (default `/admin`).
    #[must_use]
    pub fn redirect_to(mut self, url: impl Into<String>) -> Self {
        self.redirect_to = url.into();
        self
    }

    /// Failed sign-ins allowed per email and client network per minute (default 5). It can
    /// only lower the limit: since laravel-rust 0.6, `Auth::validate` holds its own cap of five
    /// a minute, and a higher value here would let the framework answer first.
    #[must_use]
    pub fn max_attempts(mut self, max: u32) -> Self {
        self.max_attempts = max.clamp(1, LOGIN_CAP);
        self
    }
}

async fn sign_in(
    ctx: FormSubmitCtx,
    redirect_to: String,
    max_attempts: u32,
) -> Result<Effects, AdminError> {
    let auth = current_auth().ok_or_else(|| {
        AdminError::internal_message(
            "LoginPage needs an auth guard: register one with TabletopServiceProvider::auth::<User>()",
        )
    })?;
    let field = |name: &str| ctx.data.get(name).and_then(Value::as_str).unwrap_or("");
    let remember = ctx
        .data
        .get("remember")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let email = field("email");
    let key = format!(
        "tbtop-login|{}|{}",
        email.trim().to_lowercase(),
        ip_network(client_ip()?)
    );
    let limit = rate_limit::Limit::per_minute(max_attempts);
    // Every attempt takes its slot before the password is checked (a success gives the count
    // back below), so parallel submissions cannot all slip past one check.
    if let Err(error) = rate_limit::attempt(&key, limit).await? {
        return Err(throttled(&error));
    }
    let Some(user) = auth.attempt(email, field("password"), remember).await? else {
        return Err(email_error(FAILED_LOGIN.to_string()));
    };
    // A user the panel's gate refuses is signed straight out and told the credentials don't
    // match (the attempt stays counted), so the sign-in page reveals nothing about who may use
    // the panel.
    if !gate_allows(&user).await? {
        auth.logout().await?;
        return Err(email_error(FAILED_LOGIN.to_string()));
    }
    rate_limit::clear(&key).await?;
    Ok(Effects::new().redirect(intended_or(redirect_to)))
}

#[async_trait]
impl Page for LoginPage {
    fn path(&self) -> &str {
        &self.path
    }

    fn title(&self) -> &str {
        "Sign in"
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
        let mut actions = vec![
            s.action("submit")
                .label("Sign in")
                .color(Color::Primary)
                .submit(),
        ];
        if let Some(ref url) = self.forgot_password_url {
            actions.push(s.action("forgot").label("Forgot password?").url(url).link());
        }
        let redirect_to = self.redirect_to.clone();
        let max_attempts = self.max_attempts;
        let form = s
            .form(
                "login",
                (
                    s.text("email")
                        .label("Email")
                        .required()
                        .rules([Rule::Email]),
                    s.password("password").label("Password").required(),
                    s.checkbox("remember").label("Remember me"),
                    s.actions_row(actions),
                ),
            )
            .unsaved_guard(false)
            .record(json!({ "email": "", "password": "", "remember": false }))
            .on_submit(move |ctx: FormSubmitCtx| sign_in(ctx, redirect_to.clone(), max_attempts));

        Ok(s.stack((s.heading("Sign in"), form)))
    }
}

/// Password-reset request page (`/admin/forgot-password`, `layout: "center"`).
pub struct ForgotPasswordPage {
    path: String,
    login_url: Option<String>,
    on_submit: AuthSubmitHandler,
}

impl ForgotPasswordPage {
    pub fn new<Fut>(on_submit: impl Fn(FormSubmitCtx) -> Fut + Send + Sync + 'static) -> Self
    where
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        Self {
            path: "forgot-password".into(),
            login_url: None,
            on_submit: from_async(on_submit),
        }
    }

    pub fn login_url(mut self, url: impl Into<String>) -> Self {
        self.login_url = Some(url.into());
        self
    }
}

#[async_trait]
impl Page for ForgotPasswordPage {
    fn path(&self) -> &str {
        &self.path
    }

    fn title(&self) -> &str {
        "Forgot password"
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
        let mut actions = vec![
            s.action("submit")
                .label("Send reset link")
                .color(Color::Primary)
                .submit(),
        ];
        if let Some(ref url) = self.login_url {
            actions.push(s.action("back").label("Back to sign in").url(url).link());
        }
        let handler = Arc::clone(&self.on_submit);
        let form = s
            .form(
                "forgotPassword",
                (
                    s.text("email")
                        .label("Email")
                        .required()
                        .rules([Rule::Email]),
                    s.actions_row(actions),
                ),
            )
            .unsaved_guard(false)
            .record(json!({ "email": "" }))
            .on_submit(move |ctx: FormSubmitCtx| handler(ctx));

        Ok(s.stack((s.heading("Forgot password"), form)))
    }
}

/// Password-reset confirmation page (`/admin/reset-password/{token}`, `layout: "center"`).
pub struct ResetPasswordPage {
    path: String,
    on_submit: AuthSubmitHandler,
}

impl ResetPasswordPage {
    pub fn new<Fut>(on_submit: impl Fn(FormSubmitCtx) -> Fut + Send + Sync + 'static) -> Self
    where
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        Self {
            path: "reset-password/{token}".into(),
            on_submit: from_async(on_submit),
        }
    }
}

#[async_trait]
impl Page for ResetPasswordPage {
    fn path(&self) -> &str {
        &self.path
    }

    fn title(&self) -> &str {
        "Reset password"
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
        let token = s.ctx.param("token").unwrap_or("").to_string();
        let handler = Arc::clone(&self.on_submit);
        let form = s
            .form(
                "resetPassword",
                (
                    s.text("email")
                        .label("Email")
                        .required()
                        .rules([Rule::Email]),
                    s.password("password")
                        .label("New password")
                        .required()
                        .rules([Rule::min(8), Rule::Confirmed]),
                    s.password("password_confirmation")
                        .label("Confirm password")
                        .required(),
                    s.actions_row([s
                        .action("submit")
                        .label("Reset password")
                        .color(Color::Primary)
                        .submit()]),
                ),
            )
            .unsaved_guard(false)
            .record(json!({
                "token": token,
                "email": "",
                "password": "",
                "password_confirmation": "",
            }))
            .on_submit(move |ctx: FormSubmitCtx| handler(ctx));

        Ok(s.stack((s.heading("Reset password"), form)))
    }
}

/// Email verification prompt page (`/admin/verify-email`, `layout: "center"`).
pub struct EmailVerificationPage {
    path: String,
    on_resend: AuthSubmitHandler,
}

impl EmailVerificationPage {
    pub fn new<Fut>(on_resend: impl Fn(FormSubmitCtx) -> Fut + Send + Sync + 'static) -> Self
    where
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        Self {
            path: "verify-email".into(),
            on_resend: from_async(on_resend),
        }
    }
}

#[async_trait]
impl Page for EmailVerificationPage {
    fn path(&self) -> &str {
        &self.path
    }

    fn title(&self) -> &str {
        "Verify email"
    }

    fn layout(&self) -> &str {
        "center"
    }

    fn in_nav(&self) -> bool {
        false
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let handler = Arc::clone(&self.on_resend);
        let form = s
            .form(
                "resendVerification",
                s.actions_row([s
                    .action("resend")
                    .label("Resend verification email")
                    .color(Color::Primary)
                    .submit()]),
            )
            .unsaved_guard(false)
            .on_submit(move |ctx: FormSubmitCtx| handler(ctx));

        Ok(s.stack((
            s.heading("Verify your email address"),
            s.display_text("Please check your inbox for a verification link before continuing.")
                .variant(TextVariant::Muted),
            form,
        )))
    }
}

/// Two-factor TOTP / recovery-code challenge page (`/admin/two-factor-challenge`, `layout: "center"`).
pub struct TwoFactorChallengePage {
    path: String,
    on_verify: AuthSubmitHandler,
}

impl TwoFactorChallengePage {
    pub fn new<Fut>(on_verify: impl Fn(FormSubmitCtx) -> Fut + Send + Sync + 'static) -> Self
    where
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        Self {
            path: "two-factor-challenge".into(),
            on_verify: from_async(on_verify),
        }
    }
}

#[async_trait]
impl Page for TwoFactorChallengePage {
    fn path(&self) -> &str {
        &self.path
    }

    fn title(&self) -> &str {
        "Two-factor authentication"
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
        let handler = Arc::clone(&self.on_verify);
        let form = s
            .form(
                "twoFactorChallenge",
                (
                    s.otp("code").label("Authentication code").length(6),
                    s.text("recovery_code")
                        .label("Or recovery code")
                        .helper_text(
                            "Enter one of your emergency recovery codes if you lost your device.",
                        ),
                    s.actions_row([s
                        .action("verify")
                        .label("Verify")
                        .color(Color::Primary)
                        .submit()]),
                ),
            )
            .unsaved_guard(false)
            .record(json!({ "code": "", "recovery_code": "" }))
            .on_submit(move |ctx: FormSubmitCtx| handler(ctx));

        Ok(s.stack((s.heading("Two-factor authentication"), form)))
    }
}

/// Signed-in user profile & password page (`/admin/profile`, `layout: "admin"`).
pub struct ProfilePage {
    path: String,
    on_update_profile: AuthSubmitHandler,
    on_update_password: Option<AuthSubmitHandler>,
}

impl ProfilePage {
    pub fn new<Fut>(
        on_update_profile: impl Fn(FormSubmitCtx) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        Self {
            path: "profile".into(),
            on_update_profile: from_async(on_update_profile),
            on_update_password: None,
        }
    }

    pub fn on_update_password<Fut>(
        mut self,
        f: impl Fn(FormSubmitCtx) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        self.on_update_password = Some(from_async(f));
        self
    }
}

#[async_trait]
impl Page for ProfilePage {
    fn path(&self) -> &str {
        &self.path
    }

    fn title(&self) -> &str {
        "Profile"
    }

    fn in_nav(&self) -> bool {
        false
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let (name, email) = s.ctx.user.as_ref().map_or_else(
            || (String::new(), String::new()),
            |user| (user.name.clone(), user.email.clone()),
        );
        let mut record = Map::new();
        record.insert("name".into(), Value::String(name));
        record.insert("email".into(), Value::String(email));

        let profile_handler = Arc::clone(&self.on_update_profile);
        let profile_form = s
            .form(
                "profile",
                (
                    s.text("name").label("Name").required(),
                    s.text("email")
                        .label("Email")
                        .required()
                        .rules([Rule::Email]),
                    s.actions_row([s
                        .action("saveProfile")
                        .label("Save profile")
                        .color(Color::Primary)
                        .submit()]),
                ),
            )
            .record(record)
            .on_submit(move |ctx: FormSubmitCtx| profile_handler(ctx));

        // The shell already shows the page title: no heading of its own (as in PHP).
        let mut children: Vec<Node> = vec![
            s.section()
                .title("Account")
                .schema(profile_form)
                .into_node(),
        ];

        if let Some(ref pw_handler) = self.on_update_password {
            let pw_form = password_form(s, Arc::clone(pw_handler));
            children.push(s.section().title("Password").schema(pw_form).into_node());
        }

        Ok(s.stack(children))
    }
}

/// The profile page's change-password form, starting empty.
fn password_form(s: &S, pw_handler: AuthSubmitHandler) -> FormBuilder {
    s.form(
        "password",
        (
            s.password("current_password")
                .label("Current password")
                .required(),
            s.password("password")
                .label("New password")
                .required()
                .rules([Rule::min(8), Rule::Confirmed]),
            s.password("password_confirmation")
                .label("Confirm password")
                .required(),
            s.actions_row([s
                .action("savePassword")
                .label("Update password")
                .color(Color::Primary)
                .submit()]),
        ),
    )
    .unsaved_guard(false)
    .record(json!({
        "current_password": "",
        "password": "",
        "password_confirmation": "",
    }))
    .on_submit(move |ctx: FormSubmitCtx| pw_handler(ctx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_attempts_stays_within_the_frameworks_cap() {
        for (set, want) in [(0, 1), (3, 3), (5, 5), (10, 5)] {
            assert_eq!(
                LoginPage::new().max_attempts(set).max_attempts,
                want,
                "{set}"
            );
        }
    }

    #[test]
    fn an_ipv6_client_is_keyed_by_its_64_network() {
        let a: IpAddr = "2001:db8:1:2:aaaa::1".parse().unwrap();
        let b: IpAddr = "2001:db8:1:2:bbbb::2".parse().unwrap();
        assert_eq!(ip_network(a), "2001:db8:1:2::/64");
        assert_eq!(ip_network(a), ip_network(b));
        assert_eq!(ip_network("203.0.113.7".parse().unwrap()), "203.0.113.7");
        assert_eq!(
            ip_network("::ffff:203.0.113.7".parse().unwrap()),
            "203.0.113.7"
        );
    }
}
