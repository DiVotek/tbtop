//! The signed-in user's profile and password (package `ProfilePage`), saved on `User`.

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

/// The signed-in user's row.
async fn signed_in(user: Option<&AuthUser>) -> Result<User, AdminError> {
    let id: i64 = user
        .ok_or_else(|| AdminError::forbidden("Sign in first."))?
        .id
        .parse()
        .map_err(|_| AdminError::bad_request("Malformed user id."))?;
    Ok(User::find_or_fail(id).await?)
}

async fn update_profile(ctx: FormSubmitCtx) -> Result<Effects, AdminError> {
    let input: ProfileInput = serde_json::from_value(Value::Object(ctx.data))?;
    let mut user = signed_in(ctx.user.as_ref()).await?;
    let email = input.email.to_lowercase();
    // As PHP's ProfilePage: the address is unique among users (the index would answer 500).
    let taken = User::query()
        .filter(User::email.eq(email.as_str()) & User::id.ne(user.id))
        .exists()
        .await?;
    if taken {
        return Err(AdminError::Validation(ValidationErrors::from([(
            "email".to_string(),
            vec!["The email has already been taken.".to_string()],
        )])));
    }
    update!(user {
        name: input.name,
        email,
    })
    .await?;
    Ok(Effects::new().notify("Profile updated."))
}

/// Checks the current password and stores the new one through the session guard, which
/// keeps this session signed in and signs the others out.
async fn update_password(ctx: FormSubmitCtx) -> Result<Effects, AdminError> {
    let input: PasswordInput = serde_json::from_value(Value::Object(ctx.data))?;
    let auth = current_auth().ok_or_else(|| AdminError::internal_message("no auth guard"))?;
    if !auth.check_password(&input.current_password).await? {
        return Err(AdminError::Validation(ValidationErrors::from([(
            "current_password".to_string(),
            vec!["The password is incorrect.".to_string()],
        )])));
    }
    auth.update_password(&input.password).await?;
    Ok(Effects::new().notify("Password updated."))
}
