//! The application's configuration: migrations, the session guard, the admin panel and
//! the web routes.

use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::model;
use tbtop_admin::prelude::{AuthUser, TabletopServiceProvider};

use crate::models::User;
use crate::{admin, routes};

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(
                TabletopServiceProvider::new(admin::panel()).auth(|user: &User| {
                    AuthUser::new(user.id.to_string(), &user.name, &user.email)
                }),
            );
        })
        .with_routing(|routing, _| {
            routing.web(routes::web::routes).health("/up");
        })
}
