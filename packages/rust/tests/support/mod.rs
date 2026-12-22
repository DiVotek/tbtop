//! A Laravel for Rust test application around a panel: the `web` stack, a session guard
//! for [`User`], and the Inertia headers the client sends.
#![allow(dead_code)]

use laravel::auth::{Authenticatable, RememberToken, UserProvider};
use laravel::hash::PasswordHash;
use laravel::testing::TestRequest;
use tbtop_admin::prelude::{AuthUser, TabletopAdmin, TabletopServiceProvider};

#[derive(Clone, Debug, Authenticatable)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub password: Option<PasswordHash>,
    pub remember_token: Option<RememberToken>,
}

impl User {
    pub fn new(id: u64, name: &str, email: &str) -> Self {
        Self {
            id,
            name: name.into(),
            email: email.into(),
            password: None,
            remember_token: None,
        }
    }
}

/// A provider with no stored users: tests sign in with `acting_as`.
#[derive(Default)]
pub struct NoUsers;

impl UserProvider for NoUsers {
    type User = User;

    async fn find(&self, _id: &u64) -> laravel::Result<Option<User>> {
        Ok(None)
    }

    async fn find_for_login(&self, _email: &str) -> laravel::Result<Option<User>> {
        Ok(None)
    }

    async fn update_password(&self, _user: &User, _password: &PasswordHash) -> laravel::Result<()> {
        Ok(())
    }

    async fn update_remember_token(&self, _user: &User, _token: &str) -> laravel::Result<()> {
        Ok(())
    }
}

/// An application serving `panels`, with the session guard mapped to [`AuthUser`].
pub fn app(panels: impl IntoIterator<Item = TabletopAdmin>) -> laravel::Application {
    app_with_key(panels, None)
}

/// [`app`] with a fixed `APP_KEY` (to sign private upload URLs in the test).
pub fn app_with_key(
    panels: impl IntoIterator<Item = TabletopAdmin>,
    key: Option<&str>,
) -> laravel::Application {
    let provider = TabletopServiceProvider::panels(panels)
        .auth(|u: &User| AuthUser::new(u.id.to_string(), &u.name, &u.email));
    let mut config = laravel::Application::configure().for_testing(env!("CARGO_MANIFEST_DIR"));
    if let Some(key) = key {
        config = config.with_env("APP_KEY", key);
    }
    config
        .with_services(|app| {
            app.instance_as(std::sync::Arc::new(NoUsers));
        })
        .with_auth(|auth, _| {
            auth.session::<NoUsers>();
        })
        .with_providers(move |providers| {
            providers.add(provider);
        })
        .create()
}

/// The headers of an Inertia visit at the panel's asset version.
pub trait InertiaVisit {
    fn inertia(self) -> Self;
}

impl InertiaVisit for TestRequest {
    fn inertia(self) -> Self {
        self.header("x-inertia", "true")
            // The panel's version is the Vite manifest hash, empty here: no build.
            .header("x-inertia-version", "")
    }
}
