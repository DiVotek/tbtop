//! Rules into the client's `constraints` map, and visibility conditions into
//! `required_*` rules.

use serde_json::{Map, Number, Value};

use crate::dsl::cond::Cond;

use super::Rule;

/// Converts rules into the wire `constraints` map (`required`, `email`, `url`, `integer`,
/// `min`, `max`, `regex`, `in`); every other rule is server-only.
pub fn to_constraints(rules: &[Rule]) -> Map<String, Value> {
    let mut out = Map::new();
    for rule in rules {
        let parsed;
        let rule = match rule {
            Rule::Raw(raw) => match Rule::try_parse(raw) {
                Ok(typed) => {
                    parsed = typed;
                    &parsed
                }
                Err(_) => continue,
            },
            typed => typed,
        };
        match rule {
            Rule::Required | Rule::Email | Rule::Url | Rule::UrlWith(_) | Rule::Integer => {
                out.insert(rule.name().into(), Value::Bool(true));
            }
            Rule::Min(n) | Rule::Max(n) => {
                out.insert(rule.name().into(), num_value(*n));
            }
            Rule::In(values) => {
                out.insert(
                    "in".into(),
                    Value::Array(values.iter().cloned().map(Value::String).collect()),
                );
            }
            Rule::Regex(pattern) => {
                out.insert("regex".into(), Value::String(pattern.bare().to_string()));
            }
            _ => {}
        }
    }
    out
}

fn num_value(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        Value::Number((n as i64).into())
    } else {
        Number::from_f64(n)
            .map(Value::Number)
            .unwrap_or_else(|| Value::String(n.to_string()))
    }
}

/// Converts a field-comparison [`Cond`] into its server-side `required_*` rule.
///
/// # Panics
///
/// Panics for an operator that has no server-side equivalent.
pub fn cond_to_required_rule(cond: &Cond) -> Rule {
    let field = cond.field().unwrap_or("").to_string();
    match cond {
        Cond::Eq { value, .. } => Rule::RequiredIf {
            field,
            values: rule_list(
                value
                    .as_array()
                    .map_or(std::slice::from_ref(value), Vec::as_slice),
            ),
        },
        Cond::In { value, .. } => Rule::RequiredIf {
            field,
            values: rule_list(value),
        },
        Cond::Neq { value, .. } => Rule::RequiredUnless {
            field,
            values: rule_list(
                value
                    .as_array()
                    .map_or(std::slice::from_ref(value), Vec::as_slice),
            ),
        },
        Cond::NotIn { value, .. } => Rule::RequiredUnless {
            field,
            values: rule_list(value),
        },
        Cond::NotEmpty { .. } => Rule::RequiredWith(vec![field]),
        Cond::Truthy { .. } => Rule::RequiredIfAccepted(field),
        Cond::Empty { .. } => Rule::RequiredWithout(vec![field]),
        other => panic!(
            "requiredIf: operator \"{}\" is not supported server-side",
            other.op().unwrap_or("")
        ),
    }
}

fn rule_value(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn rule_list(values: &[Value]) -> Vec<String> {
    values.iter().map(rule_value).collect()
}
