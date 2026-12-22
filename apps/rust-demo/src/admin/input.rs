//! Typed form input as the client sends it: a select or relation value may come as text
//! (`"3"`), and an empty date or picker as `""`.

use laravel::time::civil::Date;
use serde::de::Error;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// A record id from a select/relation (`3`, `"3"`), `None` when empty.
pub fn opt_id<'de, D: Deserializer<'de>>(de: D) -> Result<Option<i64>, D::Error> {
    match Value::deserialize(de)? {
        Value::Null => Ok(None),
        Value::Number(n) => n
            .as_i64()
            .map(Some)
            .ok_or_else(|| D::Error::custom("not an id")),
        Value::String(text) if text.trim().is_empty() => Ok(None),
        Value::String(text) => text.trim().parse().map(Some).map_err(D::Error::custom),
        other => Err(D::Error::custom(format!("not an id: {other}"))),
    }
}

/// A calendar date (`2026-12-01`), `None` when empty.
pub fn opt_date<'de, D: Deserializer<'de>>(de: D) -> Result<Option<Date>, D::Error> {
    match Option::<String>::deserialize(de)? {
        None => Ok(None),
        Some(text) if text.trim().is_empty() => Ok(None),
        Some(text) => {
            // A date-time value keeps its day.
            let day = text.get(..10).unwrap_or(&text);
            day.parse().map(Some).map_err(D::Error::custom)
        }
    }
}

/// Text, `None` when empty.
pub fn opt_text<'de, D: Deserializer<'de>>(de: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(de)?.filter(|text| !text.trim().is_empty()))
}
