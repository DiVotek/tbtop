//! The files `tbtop-admin install` writes into a Laravel for Rust skeleton app.

/// `src/admin/mod.rs`: the panel and its page list.
pub const PANEL: &str = r#"//! The admin panel at `{{prefix}}`: its pages and data backends (written by
//! `tbtop-admin install`).

mod dashboard;
mod profile;

use std::sync::Arc;

use tbtop_admin::prelude::*;
use tbtop_admin::server::SqlDriver;{{media_use}}

/// The `{{prefix}}` panel. Tables read the database through `SqlDriver`.
pub fn panel() -> TabletopAdmin {
    let config = PanelConfig::new("admin", "{{prefix}}")
        .brand_name("Admin")
        .require_auth("{{prefix}}/login")
        .user_menu_items([UserMenuItem::new("Profile", "{{prefix}}/profile").icon("user")]);

    TabletopAdmin::new(config)
        .driver(Arc::new(SqlDriver::new())){{media}}
        .pages(pages())
}

/// Every page of the panel. `make:tbtop-resource` adds the pages it writes to this list.
pub fn pages() -> Vec<Arc<dyn Page>> {
    vec![
        Arc::new(dashboard::DashboardPage),
        Arc::new(LoginPage::new()),
        Arc::new(profile::page()),
    ]
}
"#;

/// `.media(..)` and `.disk(..)` for `--media`.
pub const MEDIA: &str = "
        .disk(Arc::new(StorageDisk::public()))
        .media(Arc::new(SqlMediaLibrary::new()))";

pub const MEDIA_USE: &str = "\nuse tbtop_admin::server::SqlMediaLibrary;";

/// `src/admin/dashboard.rs`.
pub const DASHBOARD: &str = r#"//! The panel's home page.

use serde_json::json;
use tbtop_admin::prelude::*;

use crate::models::User;

pub struct DashboardPage;

#[async_trait]
impl Page for DashboardPage {
    fn path(&self) -> &str {
        ""
    }

    fn title(&self) -> &str {
        "Dashboard"
    }

    fn icon(&self) -> Option<&str> {
        Some("home")
    }

    fn nav_sort(&self) -> i32 {
        -1
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.stack((s.grid(3).schema([s
            .stat("Users")
            .value_fn(|_| async { Ok(json!(User::query().count().await?)) })
            .icon("users")]),)))
    }
}
"#;

/// `src/admin/profile.rs`: the signed-in user's name, email and password.
pub const PROFILE: &str = r#"//! The signed-in user's profile and password (`ProfilePage`), saved on `User`.

use laravel::model::update;
use serde::Deserialize;
use serde_json::Value;
use tbtop_admin::auth::current_auth;
use tbtop_admin::prelude::*;

use crate::models::User;

pub fn page() -> ProfilePage {
    ProfilePage::new(update_profile).on_update_password(update_password)
}

#[derive(Deserialize)]
struct ProfileInput {
    name: String,
    email: String,
}

#[derive(Deserialize)]
struct PasswordInput {
    current_password: String,
    password: String,
}

fn invalid(field: &str, message: &str) -> AdminError {
    AdminError::Validation(ValidationErrors::from([(
        field.to_string(),
        vec![message.to_string()],
    )]))
}

async fn update_profile(ctx: FormSubmitCtx) -> Result<Effects, AdminError> {
    let input: ProfileInput = serde_json::from_value(Value::Object(ctx.data))?;
    let id: u64 = ctx
        .user
        .as_ref()
        .ok_or_else(|| AdminError::forbidden("Sign in first."))?
        .id
        .parse()
        .map_err(|_| AdminError::bad_request("Malformed user id."))?;
    let mut user = User::find_or_fail(id).await?;
    let email = input.email.to_lowercase();
    let taken = User::query()
        .filter(User::email.eq(email.as_str()) & User::id.ne(user.id))
        .exists()
        .await?;
    if taken {
        return Err(invalid("email", "The email has already been taken."));
    }
    update!(user {
        name: input.name,
        email,
    })
    .await?;
    Ok(Effects::new().notify("Profile updated."))
}

/// Checks the current password and stores the new one through the session guard, which keeps
/// this session signed in and signs the others out.
async fn update_password(ctx: FormSubmitCtx) -> Result<Effects, AdminError> {
    let input: PasswordInput = serde_json::from_value(Value::Object(ctx.data))?;
    let auth = current_auth().ok_or_else(|| AdminError::internal_message("no auth guard"))?;
    if !auth.check_password(&input.current_password).await? {
        return Err(invalid("current_password", "The password is incorrect."));
    }
    auth.update_password(&input.password).await?;
    Ok(Effects::new().notify("Password updated."))
}
"#;

/// `src/console/admin_user.rs`: `admin:user`, which creates a user who can sign in.
pub const ADMIN_USER: &str = r#"//! `admin:user`: creates a user who can sign in to the admin panel.

use laravel::console::{Console, command};
use laravel::model::create;

use crate::models::User;

/// Create a user who can sign in to the admin panel.
#[command("admin:user")]
async fn admin_user(
    /// The user's name.
    #[arg(long)]
    name: Option<String>,
    /// The user's email address.
    #[arg(long)]
    email: Option<String>,
    /// The user's password (asked for when left out).
    #[arg(long)]
    password: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let name = match name {
        Some(name) => name,
        None => console.ask("Name").required(true).await?,
    };
    let email = match email {
        Some(email) => email,
        None => console.ask("Email").required(true).await?,
    };
    let email = email.trim().to_lowercase();
    let password = match password {
        Some(password) => password,
        None => console.password("Password").required(true).await?,
    };
    if password.chars().count() < 8 {
        console.error("The password must be at least 8 characters.");
        return Ok(1);
    }
    if User::query().filter(User::email.eq(email.as_str())).exists().await? {
        console.error(format!("A user with the email {email} already exists."));
        return Ok(1);
    }
    create!(User {
        name: &name,
        email: &email,
        password: &password,
        email_verified_at: laravel::now(),
    })
    .await?;
    console.info(format!("Created {email}. Sign in at {{prefix}}/login."));
    Ok(0)
}
"#;

/// The app's own Inertia middleware stays off the panel's routes: the panel runs its own.
pub const WITHOUT_INERTIA: &str = "
                    // The panel runs its own Inertia middleware; a second one would take its errors.
                    .without_middleware::<HandleInertiaRequests>()";

/// What `app.rs` registers: the panel's service provider with the app's `User`.
pub const PROVIDER: &str = r#"
        .with_providers(|providers| {
            providers.add(
                tbtop_admin::prelude::TabletopServiceProvider::new(crate::admin::panel())
                    .auth(|user: &crate::models::User| {
                        tbtop_admin::prelude::AuthUser::new(user.id.to_string(), &user.name, &user.email)
                    }){{without}},
            );
        })"#;
