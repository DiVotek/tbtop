//! Tabletop Admin for Laravel for Rust (`tbtop-admin`).
//!
//! Contract-first admin panel DSL, runtime validation, query driver,
//! and Laravel for Rust `ServiceProvider` / Inertia integration.

pub mod dsl;
pub mod provider;
pub mod server;
pub mod validation;

pub use dsl::*;
pub use laravel;
pub use provider::TabletopServiceProvider;
pub use server::*;
pub use validation::{ValidationErrors, validate};
