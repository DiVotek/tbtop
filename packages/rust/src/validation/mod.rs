use std::collections::HashMap;

use regex::Regex;
use serde_json::{Map, Value};

use crate::dsl::rules::{bare_pattern, parse_csv, parse_rule_pair};
use crate::server::{Clause, QueryDriver, TableQuery};

/// Validation error bag keyed by field path (matching Laravel's 422 format).
pub type ValidationErrors = HashMap<String, Vec<String>>;

/// Trims string values and converts empty strings to `Value::Null` (Laravel `TrimStrings` + `ConvertEmptyStringsToNull`).
fn normalize_value(v: &Value) -> Value {
    match v {
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Value::Null
            } else {
                Value::String(trimmed.to_string())
            }
        }
        Value::Array(arr) => Value::Array(arr.iter().map(normalize_value).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, val)| (k.clone(), normalize_value(val)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn normalize_map(data: &Map<String, Value>) -> Map<String, Value> {
    data.iter()
        .map(|(k, v)| (k.clone(), normalize_value(v)))
        .collect()
}

/// Recursively expands arbitrary-depth `.*.` wildcard paths (`a.*.b.*.c`).
fn expand_wildcard_paths(data: &Map<String, Value>, path: &str) -> Vec<String> {
    let Some((prefix, rest)) = path.split_once(".*.") else {
        return vec![path.to_string()];
    };
    let Some(Value::Array(items)) = lookup_path(data, prefix) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for idx in 0..items.len() {
        let next_path = format!("{prefix}.{idx}.{rest}");
        out.extend(expand_wildcard_paths(data, &next_path));
    }
    out
}

/// Validates `data` against `(field_path, rules)` entries (supporting arbitrary-depth `a.*.b.*.c` wildcards).
pub fn validate(
    data: &Map<String, Value>,
    entries: &[(String, Vec<String>)],
) -> Result<(), ValidationErrors> {
    let normalized = normalize_map(data);
    let mut errors: ValidationErrors = HashMap::new();

    for (path, rules) in entries {
        for concrete_path in expand_wildcard_paths(&normalized, path) {
            let val = lookup_path(&normalized, &concrete_path);
            validate_single(&concrete_path, val, rules, &normalized, &mut errors);
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Async validator that runs all synchronous rules plus `unique:<table>,<col>[,<ignore>]` and `exists:<table>,<col>` against `driver`.
pub async fn validate_with_driver(
    data: &Map<String, Value>,
    entries: &[(String, Vec<String>)],
    driver: Option<&dyn QueryDriver>,
) -> Result<(), ValidationErrors> {
    let normalized = normalize_map(data);
    let mut errors = match validate(&normalized, entries) {
        Ok(()) => HashMap::new(),
        Err(errs) => errs,
    };

    if let Some(drv) = driver {
        for (path, rules) in entries {
            for concrete_path in expand_wildcard_paths(&normalized, path) {
                let val = lookup_path(&normalized, &concrete_path);
                let Some(v) = val.filter(|v| !is_empty_value(Some(v))) else {
                    continue;
                };
                for raw in rules {
                    let (name, arg) = parse_rule_pair(raw);
                    match name {
                        "unique" => {
                            let Some(arg) = arg else { continue };
                            let parts: Vec<&str> = arg.split(',').map(str::trim).collect();
                            if parts.len() < 2 {
                                continue;
                            }
                            let table = parts[0];
                            let col = parts[1];
                            let ignore = parts.get(2).copied().filter(|s| !s.is_empty());
                            let mut tq = TableQuery::default();
                            tq.clauses.push(Clause::Eq {
                                field: col.to_string(),
                                value: v.clone(),
                            });
                            tq.per_page = 10;
                            if let Ok(res) = drv.query(table, &tq).await {
                                let duplicate = res.rows.iter().any(|row| {
                                    if let Some(ign) = ignore {
                                        let row_id = row
                                            .get("id")
                                            .map(|id| match id {
                                                Value::String(s) => s.clone(),
                                                other => other.to_string(),
                                            })
                                            .unwrap_or_default();
                                        row_id != ign
                                    } else {
                                        true
                                    }
                                });
                                if duplicate {
                                    push_err(
                                        &mut errors,
                                        &concrete_path,
                                        format!("The {concrete_path} has already been taken."),
                                    );
                                }
                            }
                        }
                        "exists" => {
                            let Some(arg) = arg else { continue };
                            let parts: Vec<&str> = arg.split(',').map(str::trim).collect();
                            if parts.len() < 2 {
                                continue;
                            }
                            let table = parts[0];
                            let col = parts[1];
                            let mut tq = TableQuery::default();
                            tq.clauses.push(Clause::Eq {
                                field: col.to_string(),
                                value: v.clone(),
                            });
                            tq.per_page = 1;
                            if let Ok(res) = drv.query(table, &tq).await
                                && res.rows.is_empty()
                            {
                                push_err(
                                    &mut errors,
                                    &concrete_path,
                                    format!("The selected {concrete_path} is invalid."),
                                );
                            }
                        }
                        _ => {}
                    }
                }
            }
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
            "date" => {
                let s = value_as_string(v).unwrap_or_default();
                if parse_iso_date(&s).is_none() {
                    push_err(
                        errors,
                        field,
                        format!("The {field} field must be a valid date."),
                    );
                }
            }
            "after" => {
                if let Some(target) = param {
                    let s = value_as_string(v).unwrap_or_default();
                    let rhs_str = lookup_path(all, target)
                        .and_then(value_as_string)
                        .unwrap_or_else(|| target.to_string());
                    match (parse_iso_date(&s), parse_iso_date(&rhs_str)) {
                        (Some(lhs), Some(rhs)) if lhs > rhs => {}
                        _ => push_err(
                            errors,
                            field,
                            format!("The {field} field must be a date after {target}."),
                        ),
                    }
                }
            }
            "before" => {
                if let Some(target) = param {
                    let s = value_as_string(v).unwrap_or_default();
                    let rhs_str = lookup_path(all, target)
                        .and_then(value_as_string)
                        .unwrap_or_else(|| target.to_string());
                    match (parse_iso_date(&s), parse_iso_date(&rhs_str)) {
                        (Some(lhs), Some(rhs)) if lhs < rhs => {}
                        _ => push_err(
                            errors,
                            field,
                            format!("The {field} field must be a date before {target}."),
                        ),
                    }
                }
            }
            _ => {}
        }
    }
}

fn parse_iso_date(raw: &str) -> Option<(i32, u32, u32)> {
    let date_part = raw.trim().split(['T', ' ']).next()?;
    let mut parts = date_part.split('-');
    let y: i32 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let max_d = match m {
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 31,
    };
    if d > max_d {
        return None;
    }
    Some((y, m, d))
}
