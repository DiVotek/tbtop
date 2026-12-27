//! The synchronous rule checks, one per Laravel rule (Laravel's `ValidatesAttributes`;
//! Node's `CHECKS`).

use std::sync::LazyLock;

use chrono::{DateTime, Days, NaiveDate, NaiveDateTime, Utc};
use regex::Regex;
use serde_json::{Map, Value};

use super::data::{get, has};
use super::decimal;
use super::messages::SizeKind;
use crate::dsl::rules::{Pattern, Rule};

/// What one rule sees of the key it checks.
pub(crate) struct Input<'a> {
    pub key: &'a str,
    pub value: &'a Value,
    pub data: &'a Map<String, Value>,
    pub size_kind: SizeKind,
}

/// Runs a synchronous rule: `Ok(None)` when `rule` is not one (markers, database and host
/// rules), an error when a regex exceeds its backtracking limit.
pub(crate) fn check(
    rule: &Rule,
    input: &Input<'_>,
) -> Result<Option<bool>, Box<fancy_regex::Error>> {
    let Input { value, data, .. } = *input;
    let size = || size_of(value, input.size_kind);
    let verdict = match rule {
        Rule::Required => filled(value),
        Rule::Present => has(data, input.key),
        Rule::Filled => !has(data, input.key) || filled(value),
        Rule::Accepted => accepted(value),
        Rule::RequiredIf { field, values } => {
            !matches_any(other(data, field), values) || filled(value)
        }
        Rule::RequiredUnless { field, values } => {
            matches_any(other(data, field), values) || filled(value)
        }
        Rule::RequiredWith(fields) => {
            !fields.iter().any(|f| filled(other(data, f))) || filled(value)
        }
        Rule::RequiredWithout(fields) => {
            fields.iter().all(|f| filled(other(data, f))) || filled(value)
        }
        Rule::RequiredIfAccepted(field) => !accepted(other(data, field)) || filled(value),
        Rule::String => value.is_string(),
        Rule::Integer => is_integer(value),
        Rule::Numeric => is_numeric(value),
        Rule::Boolean => is_boolean(value),
        Rule::Array => value.is_array() || value.is_object(),
        Rule::Email => is_email(&text(value)),
        Rule::Url => is_url(&text(value), &[]),
        Rule::UrlWith(schemes) => is_url(&text(value), schemes),
        Rule::Min(n) => size() >= *n,
        Rule::Max(n) => size() <= *n,
        Rule::Between(lo, hi) => (*lo..=*hi).contains(&size()),
        Rule::Size(n) => size() == *n,
        Rule::Digits(len) => digits(value).is_some_and(|d| d == *len),
        Rule::DigitsBetween(lo, hi) => digits(value).is_some_and(|d| (*lo..=*hi).contains(&d)),
        Rule::MultipleOf(n) => is_numeric(value) && decimal::is_multiple_of(&text(value), *n),
        Rule::Decimal(lo, hi) => is_numeric(value) && decimal::has_places(&text(value), *lo, *hi),
        Rule::Gt(p) => compare(input, p).is_some_and(|(a, b)| a > b),
        Rule::Gte(p) => compare(input, p).is_some_and(|(a, b)| a >= b),
        Rule::Lt(p) => compare(input, p).is_some_and(|(a, b)| a < b),
        Rule::Lte(p) => compare(input, p).is_some_and(|(a, b)| a <= b),
        Rule::In(allowed) => match value {
            Value::Array(items) => items.iter().all(|v| matches_any(v, allowed)),
            single => matches_any(single, allowed),
        },
        Rule::NotIn(blocked) => !matches_any(value, blocked),
        Rule::Regex(pattern) => matches(pattern, value)?.unwrap_or(false),
        Rule::NotRegex(pattern) => matches(pattern, value)?.is_some_and(|hit| !hit),
        Rule::Confirmed => {
            let confirmation = format!("{}_confirmation", input.key);
            get(data, &confirmation) == Some(value)
        }
        Rule::Same(field) => other(data, field) == value,
        Rule::Different(field) => other(data, field) != value,
        Rule::Distinct {
            strict,
            ignore_case,
        } => match value {
            Value::Array(items) => all_distinct(items.iter(), *strict, *ignore_case),
            _ => true,
        },
        Rule::Date => value.as_str().is_some_and(|s| parse_date(s).is_some()),
        Rule::After(p) => date_cmp(input, p).is_some_and(|(a, b)| a > b),
        Rule::AfterOrEqual(p) => date_cmp(input, p).is_some_and(|(a, b)| a >= b),
        Rule::Before(p) => date_cmp(input, p).is_some_and(|(a, b)| a < b),
        Rule::BeforeOrEqual(p) => date_cmp(input, p).is_some_and(|(a, b)| a <= b),
        Rule::DaterangeOrder => daterange_in_order(value),
        Rule::Alpha => value.as_str().is_some_and(|s| ALPHA.is_match(s)),
        Rule::AlphaNum => ALPHA_NUM.is_match(&text(value)),
        Rule::AlphaDash => ALPHA_DASH.is_match(&text(value)),
        Rule::Uuid => UUID.is_match(&text(value)),
        Rule::Json => value
            .as_str()
            .is_some_and(|s| serde_json::from_str::<Value>(s).is_ok()),
        Rule::Lowercase => text(value) == text(value).to_lowercase(),
        Rule::Uppercase => text(value) == text(value).to_uppercase(),
        Rule::StartsWith(list) => list.iter().any(|p| text(value).starts_with(p.as_str())),
        Rule::EndsWith(list) => list.iter().any(|p| text(value).ends_with(p.as_str())),
        Rule::Nullable
        | Rule::Sometimes
        | Rule::Bail
        | Rule::Unique { .. }
        | Rule::Exists { .. }
        | Rule::Host { .. }
        | Rule::Raw(_) => return Ok(None),
    };
    Ok(Some(verdict))
}

static ALPHA: LazyLock<Regex> = LazyLock::new(|| compile(r"^[\p{L}\p{M}]+$"));
static ALPHA_NUM: LazyLock<Regex> = LazyLock::new(|| compile(r"^[\p{L}\p{M}\p{N}]+$"));
static ALPHA_DASH: LazyLock<Regex> = LazyLock::new(|| compile(r"^[\p{L}\p{M}\p{N}_-]+$"));
static UUID: LazyLock<Regex> =
    LazyLock::new(|| compile(r"(?i)^[\da-f]{8}-[\da-f]{4}-[\da-f]{4}-[\da-f]{4}-[\da-f]{12}$"));
static EMAIL: LazyLock<Regex> = LazyLock::new(|| compile(r"^[^\s@]+@[^\s@]+\.[^\s@]+$"));
static NUMERIC: LazyLock<Regex> =
    LazyLock::new(|| compile(r"(?i)^\s*[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?\s*$"));
static INTEGER: LazyLock<Regex> = LazyLock::new(|| compile(r"^[+-]?\d+$"));
static SCHEME: LazyLock<Regex> = LazyLock::new(|| compile(r"(?i)^([a-z][a-z0-9+.-]*)://"));

fn compile(pattern: &str) -> Regex {
    Regex::new(pattern).expect("built-in validation pattern compiles")
}

/// Laravel's `validateRequired`: null, a blank string and an empty array/object are missing.
pub(crate) fn filled(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(s) => !s.trim().is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
        _ => true,
    }
}

fn other<'a>(data: &'a Map<String, Value>, field: &str) -> &'a Value {
    get(data, field).unwrap_or(&Value::Null)
}

/// A scalar as PHP would print it; anything else as an empty string.
fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn accepted(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() == Some(1.0),
        Value::String(s) => matches!(s.as_str(), "yes" | "on" | "1" | "true"),
        _ => false,
    }
}

/// In Laravel a JSON number in `in:1,2` matches loosely: compare as strings.
fn matches_any(value: &Value, params: &[String]) -> bool {
    let has = |p: &str| params.iter().any(|x| x == p);
    match value {
        Value::Bool(b) => has(if *b { "true" } else { "false" }) || has(if *b { "1" } else { "0" }),
        Value::Null => has("null"),
        Value::String(s) => has(s),
        Value::Number(n) => has(&n.to_string()),
        _ => false,
    }
}

pub(crate) fn is_numeric(value: &Value) -> bool {
    match value {
        Value::Number(n) => n.as_f64().is_some_and(f64::is_finite),
        Value::String(s) => NUMERIC.is_match(s),
        _ => false,
    }
}

fn as_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) if NUMERIC.is_match(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn is_integer(value: &Value) -> bool {
    match value {
        Value::Number(n) => {
            n.is_i64() || n.is_u64() || n.as_f64().is_some_and(|f| f.fract() == 0.0)
        }
        Value::String(s) => INTEGER.is_match(s),
        _ => false,
    }
}

fn is_boolean(value: &Value) -> bool {
    match value {
        Value::Bool(_) => true,
        Value::Number(n) => matches!(n.as_i64(), Some(0 | 1)),
        Value::String(s) => matches!(s.as_str(), "0" | "1"),
        _ => false,
    }
}

fn is_email(value: &str) -> bool {
    EMAIL.is_match(value)
}

/// Schemes that run script in an href; Laravel's url rule lists neither.
const SCRIPT_SCHEMES: [&str; 2] = ["javascript", "vbscript"];

/// Laravel's `validateUrl`: `scheme://…`, limited to `schemes` when given; never a script scheme.
fn is_url(value: &str, schemes: &[String]) -> bool {
    let Some(scheme) = SCHEME.captures(value).map(|c| c[1].to_ascii_lowercase()) else {
        return false;
    };
    if url::Url::parse(value).is_err() || SCRIPT_SCHEMES.contains(&scheme.as_str()) {
        return false;
    }
    schemes.is_empty() || schemes.iter().any(|s| s.eq_ignore_ascii_case(&scheme))
}

/// The size `min`/`max`/`size`/`between` compare: the number itself only under a numeric
/// rule, an array's length, otherwise the character count of the value as text.
pub(crate) fn size_of(value: &Value, kind: SizeKind) -> f64 {
    if kind == SizeKind::Numeric
        && let Some(n) = as_number(value)
    {
        return n;
    }
    match value {
        Value::Array(items) => items.len() as f64,
        Value::Object(map) => map.len() as f64,
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        other => text(other).chars().count() as f64,
    }
}

fn digits(value: &Value) -> Option<usize> {
    let t = text(value);
    (!t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())).then_some(t.len())
}

/// `gt`/`gte`/`lt`/`lte`: against another field's size when it exists, else a numeric literal.
fn compare(input: &Input<'_>, param: &str) -> Option<(f64, f64)> {
    if let Some(other) = get(input.data, param) {
        let numeric = is_numeric(input.value) && is_numeric(other);
        if numeric {
            return Some((as_number(input.value)?, as_number(other)?));
        }
        let same_type = std::mem::discriminant(input.value) == std::mem::discriminant(other);
        return same_type.then(|| {
            (
                size_of(input.value, input.size_kind),
                size_of(other, input.size_kind),
            )
        });
    }
    let limit: f64 = param.trim().parse().ok()?;
    (input.size_kind != SizeKind::Numeric || is_numeric(input.value))
        .then(|| (size_of(input.value, input.size_kind), limit))
}

/// `Ok(None)` when the value is neither a string nor a number (both regex rules fail then).
fn matches(pattern: &Pattern, value: &Value) -> Result<Option<bool>, Box<fancy_regex::Error>> {
    match value {
        Value::String(_) | Value::Number(_) => pattern.is_match(&text(value)).map(Some),
        _ => Ok(None),
    }
}

/// Every element differs from the others (loose string comparison unless `strict`).
pub(crate) fn all_distinct<'a>(
    items: impl Iterator<Item = &'a Value>,
    strict: bool,
    ignore_case: bool,
) -> bool {
    let mut seen = std::collections::HashSet::new();
    items
        .map(|v| distinct_key(v, strict, ignore_case))
        .all(|k| seen.insert(k))
}

pub(crate) fn distinct_key(value: &Value, strict: bool, ignore_case: bool) -> String {
    let base = match value {
        _ if strict => value.to_string(),
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    };
    if ignore_case {
        base.to_lowercase()
    } else {
        base
    }
}

/// `after`/`before`: against another field's value when it exists, else a literal date.
fn date_cmp(input: &Input<'_>, param: &str) -> Option<(NaiveDateTime, NaiveDateTime)> {
    let lhs = parse_date(input.value.as_str()?)?;
    let rhs = match get(input.data, param) {
        Some(other) => parse_date(other.as_str()?)?,
        None => parse_date(param)?,
    };
    Some((lhs, rhs))
}

/// A daterange's end not before its start; an open end, or no range at all, passes.
fn daterange_in_order(value: &Value) -> bool {
    let end = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .and_then(parse_date)
    };
    match (end("from"), end("to")) {
        (Some(from), Some(to)) => to >= from,
        _ => true,
    }
}

/// `strtotime` for the formats a form submits (ISO dates and date-times, RFC 3339) plus the
/// relative words `now`, `today`, `tomorrow` and `yesterday`; `checkdate` rejects 2024-02-30.
pub(crate) fn parse_date(raw: &str) -> Option<NaiveDateTime> {
    let s = raw.trim();
    let today = || Utc::now().date_naive().and_hms_opt(0, 0, 0);
    match s.to_ascii_lowercase().as_str() {
        "now" => return Some(Utc::now().naive_utc()),
        "today" => return today(),
        "tomorrow" => return today()?.checked_add_days(Days::new(1)),
        "yesterday" => return today()?.checked_sub_days(Days::new(1)),
        _ => {}
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.naive_utc());
    }
    const FORMATS: [&str; 4] = [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%dT%H:%M",
    ];
    FORMATS
        .iter()
        .find_map(|f| NaiveDateTime::parse_from_str(s, f).ok())
        .or_else(|| {
            NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .ok()?
                .and_hms_opt(0, 0, 0)
        })
}
