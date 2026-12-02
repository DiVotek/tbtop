//! Rules the host application implements and registers by name.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Map, Value};

/// A boxed error a host rule may fail with (reported as an internal error, never a pass).
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// A host rule's verdict on one value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleOutcome {
    Pass,
    /// Fails with the rule's [`HostRule::message`] template.
    Fail,
    /// Fails with this message instead of the template.
    FailWith(String),
}

impl From<bool> for RuleOutcome {
    fn from(passed: bool) -> Self {
        if passed { Self::Pass } else { Self::Fail }
    }
}

/// What a host rule sees of the key it checks.
#[derive(Debug, Clone, Copy)]
pub struct HostRuleInput<'a> {
    /// The concrete key (`items.0.sku`).
    pub key: &'a str,
    /// The normalized value (trimmed, empty strings as null).
    pub value: &'a Value,
    /// The rule's parameters, split like Laravel splits them (`foo:a,b` → `["a", "b"]`).
    pub params: &'a [String],
    /// The whole normalized input.
    pub data: &'a Map<String, Value>,
}

/// A validation rule the host implements, e.g. `date_format` or a domain-specific check.
///
/// Register it on [`crate::server::TabletopAdmin::host_rule`] (or a
/// [`super::Validator`]) under the Laravel rule name it answers to. A rule name with
/// neither a built-in check nor a registration fails validation closed with an internal
/// error (`500`), like Node's validator.
#[async_trait]
pub trait HostRule: Send + Sync {
    /// Checks one value. An `Err` is an internal error (`500`), not a validation failure.
    async fn check(&self, input: HostRuleInput<'_>) -> Result<RuleOutcome, BoxError>;

    /// The failure message template (`:attribute` and friends are filled in).
    fn message(&self) -> &str {
        "The :attribute field is invalid."
    }
}

/// A synchronous closure as a [`HostRule`]; build it with [`host_rule_fn`].
pub struct FnHostRule<F> {
    message: String,
    check: F,
}

/// Wraps `check` as a [`HostRule`] failing with `message`.
pub fn host_rule_fn<F>(message: impl Into<String>, check: F) -> FnHostRule<F>
where
    F: Fn(&HostRuleInput<'_>) -> bool + Send + Sync,
{
    FnHostRule {
        message: message.into(),
        check,
    }
}

#[async_trait]
impl<F> HostRule for FnHostRule<F>
where
    F: Fn(&HostRuleInput<'_>) -> bool + Send + Sync,
{
    async fn check(&self, input: HostRuleInput<'_>) -> Result<RuleOutcome, BoxError> {
        Ok((self.check)(&input).into())
    }

    fn message(&self) -> &str {
        &self.message
    }
}

/// The host rules registered by name; cheap to clone.
#[derive(Clone, Default)]
pub struct HostRules(Arc<HashMap<String, Arc<dyn HostRule>>>);

impl HostRules {
    /// Registers (or replaces) the rule answering to `name`.
    pub fn insert(&mut self, name: impl Into<String>, rule: impl HostRule + 'static) {
        Arc::make_mut(&mut self.0).insert(name.into(), Arc::new(rule));
    }

    /// The rule registered under `name`.
    pub fn get(&self, name: &str) -> Option<&Arc<dyn HostRule>> {
        self.0.get(name)
    }
}

impl fmt::Debug for HostRules {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}
