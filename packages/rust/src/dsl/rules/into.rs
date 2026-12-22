//! [`IntoRules`]: what a field's `rules(..)` accepts.

use super::Rule;

/// Converts typed [`Rule`]s, arrays of rules, or pipe-delimited Laravel rule strings into
/// typed rules, parsing every string once.
pub trait IntoRules {
    /// # Panics
    ///
    /// Panics on a malformed rule string; `owner` names the field in the message.
    fn into_rules(self, owner: &str) -> Vec<Rule>;
}

/// Former name of [`IntoRules`].
pub use IntoRules as IntoRuleStrings;

fn resolved(rule: Rule, owner: &str) -> Rule {
    match rule {
        Rule::Raw(raw) => Rule::try_parse(&raw).unwrap_or_else(|err| panic!("\"{owner}\": {err}")),
        typed => typed,
    }
}

impl IntoRules for Rule {
    fn into_rules(self, owner: &str) -> Vec<Rule> {
        vec![resolved(self, owner)]
    }
}

impl IntoRules for Vec<Rule> {
    fn into_rules(self, owner: &str) -> Vec<Rule> {
        self.into_iter().map(|r| resolved(r, owner)).collect()
    }
}

impl<const N: usize> IntoRules for [Rule; N] {
    fn into_rules(self, owner: &str) -> Vec<Rule> {
        self.into_iter().map(|r| resolved(r, owner)).collect()
    }
}

impl IntoRules for &str {
    fn into_rules(self, owner: &str) -> Vec<Rule> {
        if self.contains("regex:") {
            panic!(
                "\"{owner}\": pass regex rules as an array or Rule::regex - '|' inside the pattern would be split."
            );
        }
        self.split('|')
            .filter(|s| !s.is_empty())
            .map(|s| resolved(Rule::Raw(s.to_string()), owner))
            .collect()
    }
}

impl IntoRules for String {
    fn into_rules(self, owner: &str) -> Vec<Rule> {
        self.as_str().into_rules(owner)
    }
}

impl IntoRules for Vec<String> {
    fn into_rules(self, owner: &str) -> Vec<Rule> {
        self.into_iter()
            .map(|s| resolved(Rule::Raw(s), owner))
            .collect()
    }
}

impl<const N: usize> IntoRules for [&str; N] {
    fn into_rules(self, owner: &str) -> Vec<Rule> {
        self.into_iter()
            .map(|s| resolved(Rule::Raw(s.to_string()), owner))
            .collect()
    }
}

/// Appends rules not already present while preserving order.
pub fn append_rules(existing: &mut Vec<Rule>, incoming: Vec<Rule>) {
    for rule in incoming {
        if !existing.contains(&rule) {
            existing.push(rule);
        }
    }
}
