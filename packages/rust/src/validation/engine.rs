//! The per-key rule runner (Laravel's `Validator::passes`; Node's `checkKey`).

use std::borrow::Cow;

use serde_json::{Map, Value};

use super::checks::{self, Input, distinct_key, size_of};
use super::data::{expand_key, get, has, humanize, set};
use super::host::{HostRuleInput, RuleOutcome};
use super::messages::{self, SizeKind};
use super::{RuleEntries, ValidationEngineError, ValidationErrors, ValidationFailure, Validator};
use crate::dsl::rules::Rule;
use crate::server::translate;
use crate::server::{Clause, TableQuery, TableSource};

type EngineResult<T> = Result<T, ValidationEngineError>;

/// Entries with every [`Rule::Raw`] parsed.
type Resolved<'e> = Vec<(&'e str, Cow<'e, [Rule]>)>;

/// One concrete key a rule list applies to.
struct Target<'r> {
    key: String,
    pattern: &'r str,
    rules: &'r [Rule],
}

pub(super) async fn run(
    validator: &Validator<'_>,
    data: &Map<String, Value>,
    entries: &RuleEntries,
) -> Result<Map<String, Value>, ValidationFailure> {
    let resolved = resolve(entries)?;
    let mut errors = ValidationErrors::new();
    let mut passed = Vec::new();
    for (pattern, rules) in &resolved {
        for key in expand_key(data, pattern) {
            if !has(data, &key) && rules.contains(&Rule::Sometimes) {
                continue;
            }
            let target = Target {
                key,
                pattern,
                rules,
            };
            let failures = check_key(validator, data, &target).await?;
            if failures.is_empty() {
                passed.push(target.key);
            } else {
                errors.entry(target.key).or_default().extend(failures);
            }
        }
    }
    if !errors.is_empty() {
        return Err(ValidationFailure::Invalid(errors));
    }
    let mut validated = Map::new();
    for key in passed {
        if let Some(value) = get(data, &key) {
            set(&mut validated, &key, value.clone());
        }
    }
    Ok(validated)
}

/// Parses any [`Rule::Raw`] left in the entries; a malformed one is an internal error.
fn resolve(entries: &RuleEntries) -> EngineResult<Resolved<'_>> {
    entries
        .iter()
        .map(|(pattern, rules)| {
            if !rules.iter().any(|r| matches!(r, Rule::Raw(_))) {
                return Ok((pattern.as_str(), Cow::Borrowed(rules.as_slice())));
            }
            let parsed = rules
                .iter()
                .map(|rule| match rule {
                    Rule::Raw(raw) => Rule::try_parse(raw).map_err(|source| {
                        ValidationEngineError::MalformedRule {
                            key: pattern.clone(),
                            source,
                        }
                    }),
                    typed => Ok(typed.clone()),
                })
                .collect::<EngineResult<Vec<_>>>()?;
            Ok((pattern.as_str(), Cow::Owned(parsed)))
        })
        .collect()
}

async fn check_key(
    validator: &Validator<'_>,
    data: &Map<String, Value>,
    target: &Target<'_>,
) -> EngineResult<Vec<String>> {
    let present = has(data, &target.key);
    let value = get(data, &target.key).unwrap_or(&Value::Null);
    let nullable = target.rules.contains(&Rule::Nullable);
    let skip_optional = !present || (nullable && value.is_null());
    let bail = target.rules.contains(&Rule::Bail);
    let input = Input {
        key: &target.key,
        value,
        data,
        size_kind: size_kind(target.rules, value),
    };
    let mut failures = Vec::new();
    for rule in target.rules {
        if matches!(rule, Rule::Sometimes | Rule::Bail | Rule::Nullable) {
            continue;
        }
        let implicit = rule.is_implicit();
        if !implicit && skip_optional {
            continue;
        }
        let message = match passes(validator, rule, &input, target).await? {
            RuleOutcome::Pass => continue,
            RuleOutcome::Fail => message(validator, rule, &input, target),
            RuleOutcome::FailWith(text) => text,
        };
        failures.push(message);
        if implicit || bail {
            break;
        }
    }
    Ok(failures)
}

/// Laravel's `getSize` family: numeric under a numeric rule, array for lists, else string.
fn size_kind(rules: &[Rule], value: &Value) -> SizeKind {
    if rules
        .iter()
        .any(|r| matches!(r, Rule::Numeric | Rule::Integer | Rule::Decimal(..)))
    {
        SizeKind::Numeric
    } else if value.is_array() || rules.contains(&Rule::Array) {
        SizeKind::Array
    } else {
        SizeKind::String
    }
}

async fn passes(
    validator: &Validator<'_>,
    rule: &Rule,
    input: &Input<'_>,
    target: &Target<'_>,
) -> EngineResult<RuleOutcome> {
    match rule {
        Rule::Distinct {
            strict,
            ignore_case,
        } if target.pattern.contains('*') => {
            Ok(distinct_among_siblings(input, target, *strict, *ignore_case).into())
        }
        Rule::Unique {
            table,
            column,
            ignore,
        } => unique(validator, rule, input, table, column, ignore.as_deref()).await,
        Rule::Exists { table, column } => exists(validator, rule, input, table, column).await,
        Rule::Host { name, params } => host(validator, name, params, input).await,
        _ => match checks::check(rule, input) {
            Ok(Some(verdict)) => Ok(verdict.into()),
            Ok(None) => Err(ValidationEngineError::UnsupportedRule {
                rule: rule.name().to_string(),
                key: input.key.to_string(),
            }),
            Err(source) => Err(ValidationEngineError::Regex {
                key: input.key.to_string(),
                source,
            }),
        },
    }
}

/// `distinct` on `tags.*`: this element differs from every other key the pattern matches.
fn distinct_among_siblings(
    input: &Input<'_>,
    target: &Target<'_>,
    strict: bool,
    ignore_case: bool,
) -> bool {
    let own = distinct_key(input.value, strict, ignore_case);
    expand_key(input.data, target.pattern)
        .iter()
        .filter(|key| **key != target.key)
        .all(|key| {
            let other = get(input.data, key).unwrap_or(&Value::Null);
            distinct_key(other, strict, ignore_case) != own
        })
}

async fn lookup(
    validator: &Validator<'_>,
    rule: &Rule,
    input: &Input<'_>,
    table: &str,
    column: &str,
    per_page: usize,
) -> EngineResult<Vec<Map<String, Value>>> {
    let Some(driver) = validator.driver else {
        return Err(ValidationEngineError::MissingDriver {
            rule: rule.name().to_string(),
            key: input.key.to_string(),
        });
    };
    let mut query = TableQuery::default();
    query.clauses.push(Clause::Eq {
        field: column.to_string(),
        value: input.value.clone(),
    });
    query.per_page = per_page;
    driver
        .query(&TableSource::named(table), &query)
        .await
        .map(|result| result.rows)
        .map_err(|source| ValidationEngineError::Driver {
            rule: rule.name().to_string(),
            key: input.key.to_string(),
            table: table.to_string(),
            source,
        })
}

async fn unique(
    validator: &Validator<'_>,
    rule: &Rule,
    input: &Input<'_>,
    table: &str,
    column: &str,
    ignore: Option<&str>,
) -> EngineResult<RuleOutcome> {
    let rows = lookup(validator, rule, input, table, column, 10).await?;
    // `lookup` fails without a driver, so one is set here. A rule names a bare table, so
    // its key is the driver's own.
    let key = validator.driver.map_or("id", |driver| driver.key_name());
    let taken = rows.iter().any(|row| match ignore {
        None => true,
        Some(ignored) => row.get(key).map(id_text).as_deref() != Some(ignored),
    });
    Ok((!taken).into())
}

fn id_text(id: &Value) -> String {
    match id {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

async fn exists(
    validator: &Validator<'_>,
    rule: &Rule,
    input: &Input<'_>,
    table: &str,
    column: &str,
) -> EngineResult<RuleOutcome> {
    let rows = lookup(validator, rule, input, table, column, 1).await?;
    Ok((!rows.is_empty()).into())
}

async fn host(
    validator: &Validator<'_>,
    name: &str,
    params: &[String],
    input: &Input<'_>,
) -> EngineResult<RuleOutcome> {
    let Some(rule) = validator.host_rules.get(name) else {
        return Err(ValidationEngineError::UnsupportedRule {
            rule: name.to_string(),
            key: input.key.to_string(),
        });
    };
    let host_input = HostRuleInput {
        key: input.key,
        value: input.value,
        params,
        data: input.data,
    };
    rule.check(host_input)
        .await
        .map_err(|source| ValidationEngineError::HostRule {
            rule: name.to_string(),
            key: input.key.to_string(),
            source,
        })
}

const FALLBACK: &str = "The :attribute field is invalid.";

fn template<'v>(validator: &'v Validator<'_>, rule: &Rule, kind: SizeKind) -> Cow<'v, str> {
    // A daterange out of order reads as its end failing after_or_equal of its start.
    let name = match rule {
        Rule::DaterangeOrder => "after_or_equal",
        _ => rule.name(),
    };
    let suffix = match kind {
        SizeKind::Numeric => "numeric",
        SizeKind::Array => "array",
        SizeKind::String => "string",
    };
    let custom = validator
        .messages
        .get(&format!("{name}.{suffix}"))
        .or_else(|| validator.messages.get(name));
    if let Some(custom) = custom {
        return Cow::Borrowed(custom.as_str());
    }
    if let Rule::Host { name, .. } = rule {
        let host = validator
            .host_rules
            .get(name)
            .map(|r| r.message().to_string());
        return Cow::Owned(translate::text(host.as_deref().unwrap_or(FALLBACK)));
    }
    // Laravel's English template, translated by the app's lang files (`lang:publish uk`).
    Cow::Owned(translate::text(
        messages::template(name, kind).unwrap_or(FALLBACK),
    ))
}

fn message(
    validator: &Validator<'_>,
    rule: &Rule,
    input: &Input<'_>,
    target: &Target<'_>,
) -> String {
    // A label or the humanized key, translated by its English text like Laravel's.
    let attribute = |key: &str| {
        let label = validator.attributes.get(key).cloned();
        translate::text(&label.unwrap_or_else(|| humanize(key)))
    };
    let params = match rule {
        Rule::DaterangeOrder => vec![text_at(input.value, "from")],
        _ => rule.params(),
    };
    let first = params.first().cloned().unwrap_or_default();
    let second = params.get(1).cloned().unwrap_or_default();
    let name = rule.name();
    let lookup = |placeholder: &str| -> Option<String> {
        Some(match placeholder {
            "attribute" => validator
                .attributes
                .get(target.pattern)
                .map(|label| translate::text(label))
                .unwrap_or_else(|| attribute(&target.key)),
            "other" => attribute(&first),
            "value" => value_replacement(rule, input, &first),
            "values" => values_replacement(name, &params, &attribute),
            "min" | "size" | "digits" => first.clone(),
            "decimal" => params.join("-"),
            "max" if name == "max" => first.clone(),
            "max" => second.clone(),
            "date" if has(input.data, &first) => attribute(&first),
            "date" => first.clone(),
            _ => return None,
        })
    };
    messages::format(&template(validator, rule, input.size_kind), lookup)
}

fn text_at(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn value_replacement(rule: &Rule, input: &Input<'_>, first: &str) -> String {
    match rule {
        Rule::MultipleOf(_) => first.to_string(),
        Rule::Gt(_) | Rule::Gte(_) | Rule::Lt(_) | Rule::Lte(_) => match get(input.data, first) {
            Some(other) => format_size(size_of(other, input.size_kind)),
            None => first.to_string(),
        },
        _ => display(get(input.data, first).unwrap_or(&Value::Null)),
    }
}

fn format_size(n: f64) -> String {
    if n.fract() == 0.0 {
        format!("{}", n as i64)
    } else {
        n.to_string()
    }
}

fn values_replacement(name: &str, params: &[String], attribute: &dyn Fn(&str) -> String) -> String {
    if matches!(name, "required_with" | "required_without") {
        return params
            .iter()
            .map(|p| attribute(p))
            .collect::<Vec<_>>()
            .join(" / ");
    }
    let shown = if name.starts_with("required_") {
        params.get(1..).unwrap_or_default()
    } else {
        params
    };
    shown.join(", ")
}

fn display(value: &Value) -> String {
    match value {
        Value::Null => "empty".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}
