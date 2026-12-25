//! Laravel's Validator over the typed [`Rule`]s the DSL collects.
//!
//! [`Validator::validate`] normalizes the input like Laravel's `TrimStrings` and
//! `ConvertEmptyStringsToNull` middleware, expands `a.*.b.*.c` wildcard keys against the
//! data, runs every rule, and returns either the validated data (the normalized values of
//! the declared keys only) or a [`ValidationFailure`] that keeps "the input is invalid"
//! (`422`, a Laravel-format error bag with Laravel's English messages) apart from "the
//! validator could not decide" (`500`: an unsupported rule, a failing query driver, a host
//! rule error). Validation fails closed: a rule with no implementation never passes.
//!
//! # Why not `laravel::validation`
//!
//! Laravel for Rust ships a runtime builder (`laravel::validation::{Rules, Rule,
//! ValidationRule, DatabaseRules}`). This engine does not delegate to it because:
//!
//! - **Wildcard keys.** `Rules` names fields literally ("a dot or an asterisk in it doesn't
//!   mean a path or a wildcard"); lists are validated through `each_value`/`each::<T>()`, one
//!   level per call or through a typed `Validate` schema. The DSL produces string paths of
//!   arbitrary depth (`groups.*.items.*.code`) from nested repeaters at runtime, with no Rust
//!   type to derive a schema from.
//! - **Rule semantics.** Its `min`/`max` are split into `min_length`/`min_value` chosen by the
//!   Rust type, while Laravel (and the PHP/Node stacks) pick the size family from the sibling
//!   rules (`integer`/`numeric`) and the value. Its `regex` uses the `regex` crate (no
//!   lookaround), so PCRE literals such as `/^(?=.*\d).+$/` cannot be expressed.
//! - **Database rules.** `Unique`/`Exists` query `laravel::db` models through the request's
//!   connection; this crate's tables live behind its own [`QueryDriver`], which the builder
//!   cannot call.
//! - **Validated data.** The panel needs the validated payload restricted to the declared
//!   keys (repeater wildcards included) to hand to submit handlers, which the builder only
//!   produces by decoding into a typed struct.
//!
//! The messages, the `422` bag shape and the rule set follow PHP and Node instead.

mod checks;
mod data;
mod decimal;
mod engine;
mod host;
mod messages;
pub mod pattern;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use indexmap::IndexMap;
use serde_json::{Map, Value};

pub use self::data::{declared_keys_only, humanize, normalize};
pub use self::host::{
    BoxError, FnHostRule, HostRule, HostRuleInput, HostRules, RuleOutcome, host_rule_fn,
};
pub use self::pattern::{Pattern, PatternError};
use crate::dsl::rules::{Rule, RuleError};
use crate::error::AdminError;
use crate::server::QueryDriver;

/// Validation error bag keyed by concrete field path (Laravel's 422 format), in rule order.
pub type ValidationErrors = IndexMap<String, Vec<String>>;

/// `(field path, rules)` pairs; a path may hold `*` wildcards (`items.*.sku`).
pub type RuleEntries = [(String, Vec<Rule>)];

/// Why validation did not produce validated data.
#[derive(Debug, thiserror::Error)]
pub enum ValidationFailure {
    /// The input broke at least one rule: answer `422` with this bag.
    #[error("the given data was invalid")]
    Invalid(ValidationErrors),
    /// The validator could not decide: answer `500`.
    #[error(transparent)]
    Internal(#[from] ValidationEngineError),
}

/// An internal validation error: the rules or their backends are broken, not the input.
#[derive(Debug, thiserror::Error)]
pub enum ValidationEngineError {
    #[error(
        "validation rule \"{rule}\" (on \"{key}\") is not supported; register it as a host rule"
    )]
    UnsupportedRule { rule: String, key: String },
    #[error("validation rule on \"{key}\" is malformed: {source}")]
    MalformedRule { key: String, source: RuleError },
    #[error("validation rule \"{rule}\" (on \"{key}\") needs a query driver")]
    MissingDriver { rule: String, key: String },
    #[error("validation rule \"{rule}\" (on \"{key}\") could not query \"{table}\": {source}")]
    Driver {
        rule: String,
        key: String,
        table: String,
        source: crate::error::DriverError,
    },
    #[error("regex on \"{key}\" could not be evaluated: {source}")]
    Regex {
        key: String,
        source: Box<fancy_regex::Error>,
    },
    #[error("host rule \"{rule}\" (on \"{key}\") failed: {source}")]
    HostRule {
        rule: String,
        key: String,
        source: BoxError,
    },
}

impl From<ValidationFailure> for AdminError {
    fn from(failure: ValidationFailure) -> Self {
        match failure {
            ValidationFailure::Invalid(errors) => Self::Validation(errors),
            ValidationFailure::Internal(err) => Self::internal(err),
        }
    }
}

/// Runs rules against request input; configure it per request (it borrows the driver).
#[derive(Clone, Default)]
pub struct Validator<'a> {
    driver: Option<&'a dyn QueryDriver>,
    host_rules: HostRules,
    attributes: HashMap<String, String>,
    messages: HashMap<String, String>,
}

impl<'a> Validator<'a> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The driver `unique`/`exists` query. Without one, those rules fail closed.
    #[must_use]
    pub fn driver(mut self, driver: &'a dyn QueryDriver) -> Self {
        self.driver = Some(driver);
        self
    }

    /// Registers a [`HostRule`] answering to the Laravel rule `name`.
    #[must_use]
    pub fn host_rule(mut self, name: impl Into<String>, rule: impl HostRule + 'static) -> Self {
        self.host_rules.insert(name, rule);
        self
    }

    /// Uses this registry of host rules (replacing any registered so far).
    #[must_use]
    pub fn host_rules(mut self, rules: HostRules) -> Self {
        self.host_rules = rules;
        self
    }

    /// The `:attribute` name for a key or pattern (default: the humanized key).
    #[must_use]
    pub fn attribute(mut self, key: impl Into<String>, label: impl Into<String>) -> Self {
        self.attributes.insert(key.into(), label.into());
        self
    }

    /// Adds `:attribute` names for many keys or patterns at once (see [`Self::attribute`]).
    #[must_use]
    pub fn attributes<K, L>(mut self, labels: impl IntoIterator<Item = (K, L)>) -> Self
    where
        K: Into<String>,
        L: Into<String>,
    {
        self.attributes.extend(
            labels
                .into_iter()
                .map(|(key, label)| (key.into(), label.into())),
        );
        self
    }

    /// Overrides a message template by rule (`min`) or rule and size family (`min.string`).
    #[must_use]
    pub fn message(mut self, rule: impl Into<String>, template: impl Into<String>) -> Self {
        self.messages.insert(rule.into(), template.into());
        self
    }

    /// Validates `input`, returning the normalized values of the declared keys.
    ///
    /// # Errors
    ///
    /// [`ValidationFailure::Invalid`] with the error bag when a rule fails;
    /// [`ValidationFailure::Internal`] when a rule cannot be evaluated.
    pub async fn validate(
        &self,
        input: &Map<String, Value>,
        entries: &RuleEntries,
    ) -> Result<Map<String, Value>, ValidationFailure> {
        engine::run(self, &normalize(input), entries).await
    }

    /// The normalized input restricted to the declared keys, without checking any rule
    /// (an action marked `without_validation`).
    pub fn declared_only(
        &self,
        input: &Map<String, Value>,
        entries: &RuleEntries,
    ) -> Map<String, Value> {
        declared_keys_only(&normalize(input), entries.iter().map(|(k, _)| k.as_str()))
    }
}

/// Validates without a query driver or host rules (see [`Validator::validate`]).
///
/// # Errors
///
/// See [`Validator::validate`].
pub async fn validate(
    data: &Map<String, Value>,
    entries: &RuleEntries,
) -> Result<Map<String, Value>, ValidationFailure> {
    Validator::new().validate(data, entries).await
}

/// Validates with `unique`/`exists` answered by `driver` (see [`Validator::validate`]).
///
/// # Errors
///
/// See [`Validator::validate`].
pub async fn validate_with_driver(
    data: &Map<String, Value>,
    entries: &RuleEntries,
    driver: Option<&dyn QueryDriver>,
) -> Result<Map<String, Value>, ValidationFailure> {
    let mut validator = Validator::new();
    validator.driver = driver;
    validator.validate(data, entries).await
}
