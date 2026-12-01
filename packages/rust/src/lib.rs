//! Tabletop Admin for Laravel for Rust (`tbtop-admin`).
//!
//! Contract-first admin panel DSL, runtime validation, query driver,
//! and Laravel for Rust `ServiceProvider` / Inertia integration.

pub mod auth;
pub mod dsl;
pub mod provider;
pub mod server;
pub mod validation;

pub use auth::*;
pub use dsl::*;
pub use laravel;
pub use provider::{PanelRegistry, TabletopServiceProvider};
pub use server::*;
pub use validation::{ValidationErrors, validate};
