//! The tbtop-admin reference application on Laravel for Rust: models, migrations and
//! seeders as `apps/demo`, with its admin pages on the `tbtop-admin` DSL.

pub mod admin;
mod app;
pub mod lexical;
pub mod models;
mod routes;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod testing;

pub use app::configure;
