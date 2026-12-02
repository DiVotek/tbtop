//! Tabletop Admin for Laravel for Rust (`tbtop-admin`).
//!
//! Contract-first admin panel DSL, runtime validation, query driver,
//! and Laravel for Rust `ServiceProvider` / Inertia integration.

pub mod auth;
pub mod dsl;
pub mod error;
pub mod provider;
pub mod server;
pub mod validation;

pub use async_trait::async_trait;
pub use auth::*;
pub use dsl::*;
pub use error::AdminError;
pub use error::{DriverError, StorageError};
pub use laravel;
pub use provider::{PanelRegistry, TabletopServiceProvider, UserMapper, serve_vite_asset};
pub use server::*;
pub use validation::{
    HostRule, HostRuleInput, HostRules, RuleOutcome, ValidationEngineError, ValidationErrors,
    ValidationFailure, Validator, host_rule_fn, validate, validate_with_driver,
};
