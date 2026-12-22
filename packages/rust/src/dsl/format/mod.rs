//! Server-side value formatting shared by table cells and `displayValue` (PHP's
//! `KindFormat`): `date` / `datetime` / `time` bake a PHP-formatted string, `number` with
//! decimals and `money` bake `number_format` output, every other kind passes through.

mod php_date;

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

pub use php_date::format_php_date;

/// PHP `is_numeric`: a number, or text holding one (surrounding whitespace allowed).
static NUMERIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?\s*$").expect("valid numeric pattern")
});

/// The default PHP format of each date kind.
fn default_date_format(kind: &str) -> Option<&'static str> {
    match kind {
        "date" => Some("Y-m-d"),
        "datetime" => Some("Y-m-d H:i:s"),
        "time" => Some("H:i"),
        _ => None,
    }
}

/// `KindFormat::apply($kind, $meta, $value)`: the value a cell of `kind` shows, given the
/// column's kind metadata (`format`, `decimals`, `currency`). `null` and `""` pass through,
/// as does a value its kind cannot format (an unparseable date, non-numeric money).
#[must_use]
pub fn kind_format(kind: &str, meta: &Map<String, Value>, value: &Value) -> Value {
    if value.is_null() || value.as_str() == Some("") {
        return value.clone();
    }
    if let Some(default) = default_date_format(kind) {
        let format = meta
            .get("format")
            .and_then(Value::as_str)
            .unwrap_or(default);
        return match value {
            Value::String(raw) => Value::String(format_php_date(raw, format)),
            other => other.clone(),
        };
    }
    let numeric = php_numeric(value);
    match (kind, numeric) {
        ("number", Some(n)) => match meta.get("decimals").and_then(Value::as_u64) {
            Some(decimals) => Value::String(number_format(n, decimals as usize)),
            None => value.clone(),
        },
        ("money", Some(n)) => match meta.get("currency").and_then(Value::as_str) {
            Some(currency) => Value::String(format!("{} {currency}", number_format(n / 100.0, 2))),
            None => value.clone(),
        },
        _ => value.clone(),
    }
}

/// The number `value` holds when PHP's `is_numeric` accepts it.
pub(crate) fn php_numeric(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64().filter(|f| f.is_finite()),
        Value::String(s) if NUMERIC.is_match(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// PHP `number_format($n, $decimals)`: rounded half away from zero, `,` between thousands,
/// `.` before the decimals, never `-0`.
#[must_use]
pub fn number_format(n: f64, decimals: usize) -> String {
    let factor = 10f64.powi(i32::try_from(decimals).unwrap_or(i32::MAX));
    let rounded = n.signum() * ((n.abs() * factor + 1e-9).round() / factor);
    let formatted = format!("{:.decimals$}", rounded.abs());
    let (whole, fraction) = match formatted.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (formatted.as_str(), None),
    };
    let mut grouped = String::with_capacity(whole.len() + whole.len() / 3);
    for (idx, ch) in whole.chars().enumerate() {
        if idx > 0 && (whole.len() - idx) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let negative = rounded < 0.0 && formatted.chars().any(|c| c.is_ascii_digit() && c != '0');
    let sign = if negative { "-" } else { "" };
    match fraction {
        Some(f) => format!("{sign}{grouped}.{f}"),
        None => format!("{sign}{grouped}"),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn meta(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn number_format_matches_php() {
        assert_eq!(number_format(1234.5, 2), "1,234.50");
        assert_eq!(number_format(1_234_567.0, 0), "1,234,567");
        assert_eq!(number_format(2.675, 2), "2.68");
        assert_eq!(number_format(-0.001, 2), "0.00");
        assert_eq!(number_format(-1234.5, 0), "-1,235");
        assert_eq!(number_format(999.0, 0), "999");
    }

    #[test]
    fn kinds_format_like_php() {
        let date = meta(json!({ "format": "d.m.Y" }));
        assert_eq!(
            kind_format("date", &date, &json!("2026-11-30 14:05:00")),
            json!("30.11.2026")
        );
        assert_eq!(
            kind_format("datetime", &Map::new(), &json!("2026-11-30T14:05:00")),
            json!("2026-11-30 14:05:00")
        );
        assert_eq!(
            kind_format("time", &Map::new(), &json!("2026-11-30 14:05:00")),
            json!("14:05")
        );
        let decimals = meta(json!({ "decimals": 1 }));
        assert_eq!(
            kind_format("number", &decimals, &json!("12.34")),
            json!("12.3")
        );
        assert_eq!(
            kind_format("number", &Map::new(), &json!(12.34)),
            json!(12.34)
        );
        assert_eq!(
            kind_format("number", &decimals, &json!("abc")),
            json!("abc")
        );
        let money = meta(json!({ "currency": "USD" }));
        assert_eq!(
            kind_format("money", &money, &json!(12345)),
            json!("123.45 USD")
        );
        assert_eq!(kind_format("date", &date, &Value::Null), Value::Null);
        assert_eq!(kind_format("date", &date, &json!("")), json!(""));
        assert_eq!(kind_format("text", &date, &json!("x")), json!("x"));
    }
}
