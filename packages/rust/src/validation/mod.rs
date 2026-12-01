use std::collections::HashMap;

use regex::Regex;
use serde_json::{Map, Value};

use crate::dsl::rules::{bare_pattern, parse_csv, parse_rule_pair};

/// Validation error bag keyed by field path (matching Laravel's 422 format).
pub type ValidationErrors = HashMap<String, Vec<String>>;

/// Validates `data` against `(field_path, rules)` entries (supporting `repeater.*.field` wildcards).
pub fn validate(
    data: &Map<String, Value>,
    entries: &[(String, Vec<String>)],
) -> Result<(), ValidationErrors> {
    let mut errors: ValidationErrors = HashMap::new();

    for (path, rules) in entries {
        if path.contains(".*.") {
            let (prefix, rest) = path.split_once(".*.").expect("wildcard split");
            if let Some(Value::Array(items)) = lookup_path(data, prefix) {
                for (idx, item) in items.iter().enumerate() {
                    let concrete_path = format!("{prefix}.{idx}.{rest}");
                    let val = item.as_object().and_then(|m| lookup_path(m, rest));
                    validate_single(&concrete_path, val, rules, data, &mut errors);
                }
            }
        } else {
            let val = lookup_path(data, path);
            validate_single(path, val, rules, data, &mut errors);
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn lookup_path<'a>(data: &'a Map<String, Value>, path: &str) -> Option<&'a Value> {
    let mut parts = path.split('.');
    let first = parts.next()?;
    let mut cur = data.get(first)?;
    for part in parts {
        match cur {
            Value::Object(m) => cur = m.get(part)?,
            Value::Array(arr) => {
                let idx: usize = part.parse().ok()?;
                cur = arr.get(idx)?;
            }
            _ => return None,
        }
    }
    Some(cur)
}

fn is_empty_value(val: Option<&Value>) -> bool {
    match val {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        Some(Value::Array(a)) => a.is_empty(),
        _ => false,
    }
}

fn value_as_string(val: &Value) -> Option<String> {
    match val {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(if *b { "true" } else { "false" }.into()),
        _ => None,
    }
}

fn value_as_f64(val: &Value) -> Option<f64> {
    match val {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn push_err(errors: &mut ValidationErrors, field: &str, msg: String) {
    errors.entry(field.to_string()).or_default().push(msg);
}

fn validate_single(
    field: &str,
    val: Option<&Value>,
    rules: &[String],
    all: &Map<String, Value>,
    errors: &mut ValidationErrors,
) {
    let is_nullable = rules.iter().any(|r| r == "nullable");
    let is_numeric_context = rules
        .iter()
        .any(|r| matches!(r.as_str(), "integer" | "numeric"));

    for raw_rule in rules {
        let (name, param) = parse_rule_pair(raw_rule);

        // Conditional / presence rules run even when value is empty.
        match name {
            "nullable" => continue,
            "required" => {
                if is_empty_value(val) {
                    push_err(errors, field, format!("The {field} field is required."));
                }
                continue;
            }
            "required_if" => {
                if let Some(p) = param {
                    let parts = parse_csv(p);
                    if parts.len() >= 2 {
                        let other_val = lookup_path(all, &parts[0]).and_then(value_as_string);
                        if other_val.as_deref() == Some(parts[1].as_str()) && is_empty_value(val) {
                            push_err(
                                errors,
                                field,
                                format!(
                                    "The {field} field is required when {} is {}.",
                                    parts[0], parts[1]
                                ),
                            );
                        }
                    }
                }
                continue;
            }
            "required_unless" => {
                if let Some(p) = param {
                    let parts = parse_csv(p);
                    if parts.len() >= 2 {
                        let other_val = lookup_path(all, &parts[0]).and_then(value_as_string);
                        if other_val.as_deref() != Some(parts[1].as_str()) && is_empty_value(val) {
                            push_err(
                                errors,
                                field,
                                format!(
                                    "The {field} field is required unless {} is {}.",
                                    parts[0], parts[1]
                                ),
                            );
                        }
                    }
                }
                continue;
            }
            "required_with" => {
                if let Some(p) = param {
                    let any_present = parse_csv(p)
                        .iter()
                        .any(|f| !is_empty_value(lookup_path(all, f)));
                    if any_present && is_empty_value(val) {
                        push_err(
                            errors,
                            field,
                            format!("The {field} field is required when {p} is present."),
                        );
                    }
                }
                continue;
            }
            "required_without" => {
                if let Some(p) = param {
                    let any_missing = parse_csv(p)
                        .iter()
                        .any(|f| is_empty_value(lookup_path(all, f)));
                    if any_missing && is_empty_value(val) {
                        push_err(
                            errors,
                            field,
                            format!("The {field} field is required when {p} is not present."),
                        );
                    }
                }
                continue;
            }
            "required_if_accepted" => {
                if let Some(other) = param {
                    let accepted = matches!(
                        lookup_path(all, other),
                        Some(Value::Bool(true)) | Some(Value::Number(_)) | Some(Value::String(_))
                    ) && match lookup_path(all, other) {
                        Some(Value::String(s)) => {
                            matches!(s.as_str(), "1" | "true" | "yes" | "on")
                        }
                        Some(Value::Number(n)) => n.as_i64() == Some(1),
                        Some(Value::Bool(b)) => *b,
                        _ => false,
                    };
                    if accepted && is_empty_value(val) {
                        push_err(
                            errors,
                            field,
                            format!("The {field} field is required when {other} is accepted."),
                        );
                    }
                }
                continue;
            }
            _ => {}
        }

        // Skip remaining checks if value is empty/null (unless required caught it above).
        let Some(v) = val else { continue };
        if v.is_null() || (is_nullable && is_empty_value(Some(v))) {
            continue;
        }
        if matches!(v, Value::String(s) if s.is_empty()) {
            continue;
        }

        match name {
            "string" => {
                if !v.is_string() {
                    push_err(
                        errors,
                        field,
                        format!("The {field} field must be a string."),
                    );
                }
            }
            "integer" => {
                let ok = match v {
                    Value::Number(n) => n.is_i64() || n.is_u64(),
                    Value::String(s) => s.trim().parse::<i64>().is_ok(),
                    _ => false,
                };
                if !ok {
                    push_err(
                        errors,
                        field,
                        format!("The {field} field must be an integer."),
                    );
                }
            }
            "numeric" => {
                if value_as_f64(v).is_none() {
                    push_err(
                        errors,
                        field,
                        format!("The {field} field must be a number."),
                    );
                }
            }
            "boolean" => {
                let ok = match v {
                    Value::Bool(_) => true,
                    Value::Number(n) => matches!(n.as_i64(), Some(0 | 1)),
                    Value::String(s) => matches!(s.as_str(), "0" | "1" | "true" | "false"),
                    _ => false,
                };
                if !ok {
                    push_err(
                        errors,
                        field,
                        format!("The {field} field must be true or false."),
                    );
                }
            }
            "array" => {
                if !v.is_array() {
                    push_err(
                        errors,
                        field,
                        format!("The {field} field must be an array."),
                    );
                }
            }
            "email" => {
                let s = value_as_string(v).unwrap_or_default();
                let parts: Vec<&str> = s.split('@').collect();
                let valid = parts.len() == 2
                    && !parts[0].is_empty()
                    && parts[1].contains('.')
                    && !parts[1].starts_with('.')
                    && !parts[1].ends_with('.');
                if !valid {
                    push_err(
                        errors,
                        field,
                        format!("The {field} field must be a valid email address."),
                    );
                }
            }
            "url" => {
                let s = value_as_string(v).unwrap_or_default();
                let valid = url::Url::parse(&s)
                    .map(|u| matches!(u.scheme(), "http" | "https"))
                    .unwrap_or(false);
                if !valid {
                    push_err(
                        errors,
                        field,
                        format!("The {field} field must be a valid URL."),
                    );
                }
            }
            "min" => {
                if let Some(limit) = param.and_then(|p| p.parse::<f64>().ok()) {
                    let ok = match v {
                        Value::Array(a) => (a.len() as f64) >= limit,
                        Value::String(s) if !is_numeric_context => {
                            (s.chars().count() as f64) >= limit
                        }
                        _ => value_as_f64(v).map(|n| n >= limit).unwrap_or(false),
                    };
                    if !ok {
                        push_err(
                            errors,
                            field,
                            format!("The {field} field must be at least {limit}."),
                        );
                    }
                }
            }
            "max" => {
                if let Some(limit) = param.and_then(|p| p.parse::<f64>().ok()) {
                    let ok = match v {
                        Value::Array(a) => (a.len() as f64) <= limit,
                        Value::String(s) if !is_numeric_context => {
                            (s.chars().count() as f64) <= limit
                        }
                        _ => value_as_f64(v).map(|n| n <= limit).unwrap_or(false),
                    };
                    if !ok {
                        push_err(
                            errors,
                            field,
                            format!("The {field} field must not be greater than {limit}."),
                        );
                    }
                }
            }
            "between" => {
                if let Some(p) = param {
                    let parts: Vec<f64> = parse_csv(p)
                        .iter()
                        .filter_map(|s| s.parse::<f64>().ok())
                        .collect();
                    if parts.len() == 2 {
                        let (lo, hi) = (parts[0], parts[1]);
                        let ok = match v {
                            Value::Array(a) => {
                                let len = a.len() as f64;
                                len >= lo && len <= hi
                            }
                            Value::String(s) if !is_numeric_context => {
                                let len = s.chars().count() as f64;
                                len >= lo && len <= hi
                            }
                            _ => value_as_f64(v).map(|n| n >= lo && n <= hi).unwrap_or(false),
                        };
                        if !ok {
                            push_err(
                                errors,
                                field,
                                format!("The {field} field must be between {lo} and {hi}."),
                            );
                        }
                    }
                }
            }
            "digits" => {
                if let Some(len) = param.and_then(|p| p.parse::<usize>().ok()) {
                    let s = value_as_string(v).unwrap_or_default();
                    if s.len() != len || !s.chars().all(|c| c.is_ascii_digit()) {
                        push_err(
                            errors,
                            field,
                            format!("The {field} field must be {len} digits."),
                        );
                    }
                }
            }
            "in" => {
                if let Some(p) = param {
                    let allowed = parse_csv(p);
                    let ok = match v {
                        Value::Array(arr) => arr.iter().all(|item| {
                            value_as_string(item)
                                .map(|s| allowed.contains(&s))
                                .unwrap_or(false)
                        }),
                        _ => value_as_string(v)
                            .map(|s| allowed.contains(&s))
                            .unwrap_or(false),
                    };
                    if !ok {
                        push_err(errors, field, format!("The selected {field} is invalid."));
                    }
                }
            }
            "not_in" => {
                if let Some(p) = param {
                    let blocked = parse_csv(p);
                    if let Some(s) = value_as_string(v)
                        && blocked.contains(&s)
                    {
                        push_err(errors, field, format!("The selected {field} is invalid."));
                    }
                }
            }
            "regex" => {
                if let Some(p) = param {
                    let pat = bare_pattern(p);
                    if let Ok(re) = Regex::new(&pat) {
                        let s = value_as_string(v).unwrap_or_default();
                        if !re.is_match(&s) {
                            push_err(
                                errors,
                                field,
                                format!("The {field} field format is invalid."),
                            );
                        }
                    }
                }
            }
            "confirmed" => {
                let conf_key = format!("{field}_confirmation");
                if lookup_path(all, &conf_key) != Some(v) {
                    push_err(
                        errors,
                        field,
                        format!("The {field} field confirmation does not match."),
                    );
                }
            }
            "same" => {
                if let Some(other) = param
                    && lookup_path(all, other) != Some(v)
                {
                    push_err(
                        errors,
                        field,
                        format!("The {field} field must match {other}."),
                    );
                }
            }
            "different" => {
                if let Some(other) = param
                    && lookup_path(all, other) == Some(v)
                {
                    push_err(
                        errors,
                        field,
                        format!("The {field} field and {other} must be different."),
                    );
                }
            }
            "alpha" => {
                let s = value_as_string(v).unwrap_or_default();
                if !s.chars().all(char::is_alphabetic) {
                    push_err(
                        errors,
                        field,
                        format!("The {field} field must only contain letters."),
                    );
                }
            }
            "alpha_num" => {
                let s = value_as_string(v).unwrap_or_default();
                if !s.chars().all(char::is_alphanumeric) {
                    push_err(
                        errors,
                        field,
                        format!("The {field} field must only contain letters and numbers."),
                    );
                }
            }
            "uuid" => {
                let s = value_as_string(v).unwrap_or_default();
                if uuid::Uuid::parse_str(&s).is_err() {
                    push_err(
                        errors,
                        field,
                        format!("The {field} field must be a valid UUID."),
                    );
                }
            }
            "json" => {
                let s = value_as_string(v).unwrap_or_default();
                if serde_json::from_str::<Value>(&s).is_err() {
                    push_err(
                        errors,
                        field,
                        format!("The {field} field must be a valid JSON string."),
                    );
                }
            }
            _ => {}
        }
    }
}
