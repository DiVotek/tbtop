//! Turns the JSON values a [`TableQuery`](crate::server::TableQuery) or an update carries into
//! values the query builder binds, typed by the column they meet.
//!
//! Request values mostly arrive as strings (`?filter.status=1`). SQLite and MySQL compare a
//! string with a number or a date by converting it, but PostgreSQL refuses `integer = text`, so
//! each value binds as its column's type. A value that cannot be that type (`abc` for an integer
//! column) cannot match any row: predicates treat it as "no match" and writes reject it.

use std::borrow::Cow;

use laravel::db::{Driver, Value as DbValue};
use laravel::numeric::Decimal;
use laravel::time::civil::{Date, DateTime, Time};
use laravel::time::{Timestamp, tz::TimeZone};
use serde_json::Value;

use super::schema::ColumnKind;
use crate::error::DriverError;

/// `value` bound as a `kind` column, or `None` when it cannot be one. `null` is not handled
/// here: predicates test it with `IS NULL`, writes with [`typed_null`].
pub(super) fn coerce(kind: ColumnKind, driver: Driver, value: &Value) -> Option<DbValue<'static>> {
    let postgres = driver == Driver::Postgres;
    match kind {
        ColumnKind::Integer => int_of(value).map(|n| DbValue::BigInteger(Some(n))),
        ColumnKind::Float => float_of(value).map(|n| DbValue::Double(Some(n))),
        ColumnKind::Decimal => text_of(value)
            .and_then(|s| s.trim().parse::<Decimal>().ok())
            .map(|d| DbValue::Decimal(Some(Cow::Owned(d)))),
        ColumnKind::Boolean => bool_of(value).map(|b| DbValue::Boolean(Some(b))),
        ColumnKind::Json => Some(DbValue::json(value)),
        // Only PostgreSQL refuses to compare these with text; elsewhere the stored text is
        // compared as written, as Laravel's query builder does.
        ColumnKind::Date if postgres => text_of(value)
            .and_then(|s| parse_date(&s))
            .map(|d| DbValue::Date(Some(d))),
        ColumnKind::DateTime if postgres => text_of(value)
            .and_then(|s| parse_datetime(&s))
            .map(|d| DbValue::DateTime(Some(d))),
        ColumnKind::Timestamp if postgres => text_of(value)
            .and_then(|s| parse_timestamp(&s))
            .map(|t| DbValue::Timestamp(Some(t))),
        ColumnKind::Time if postgres => text_of(value)
            .and_then(|s| s.trim().parse::<Time>().ok())
            .map(|t| DbValue::Time(Some(t))),
        ColumnKind::Uuid if postgres => text_of(value)
            .and_then(|s| uuid::Uuid::parse_str(s.trim()).ok())
            .map(|u| DbValue::Uuid(Some(u))),
        ColumnKind::Binary => {
            text_of(value).map(|s| DbValue::Binary(Some(Cow::Owned(s.into_bytes()))))
        }
        ColumnKind::Text
        | ColumnKind::Date
        | ColumnKind::DateTime
        | ColumnKind::Timestamp
        | ColumnKind::Time
        | ColumnKind::Uuid => text_of(value).map(|s| DbValue::Text(Some(Cow::Owned(s)))),
    }
}

/// The value an update writes to `column`: `null` as a NULL of the column's type, anything else
/// through [`coerce`], rejecting a value the column cannot hold.
pub(super) fn coerce_write(
    kind: ColumnKind,
    driver: Driver,
    column: &str,
    value: &Value,
) -> Result<DbValue<'static>, DriverError> {
    if value.is_null() {
        return Ok(typed_null(kind, driver));
    }
    coerce(kind, driver, value).ok_or_else(|| {
        DriverError::Unsupported(format!(
            "value {value} does not fit column `{column}` ({kind:?})"
        ))
    })
}

/// A NULL that PostgreSQL accepts for a `kind` column (an untyped text NULL is refused by an
/// integer column there).
pub(super) fn typed_null(kind: ColumnKind, driver: Driver) -> DbValue<'static> {
    let postgres = driver == Driver::Postgres;
    match kind {
        ColumnKind::Integer => DbValue::BigInteger(None),
        ColumnKind::Float => DbValue::Double(None),
        ColumnKind::Decimal => DbValue::Decimal(None),
        ColumnKind::Boolean => DbValue::Boolean(None),
        ColumnKind::Json => DbValue::Json(None),
        ColumnKind::Binary => DbValue::Binary(None),
        ColumnKind::Date if postgres => DbValue::Date(None),
        ColumnKind::DateTime if postgres => DbValue::DateTime(None),
        ColumnKind::Timestamp if postgres => DbValue::Timestamp(None),
        ColumnKind::Time if postgres => DbValue::Time(None),
        ColumnKind::Uuid if postgres => DbValue::Uuid(None),
        _ => DbValue::Text(None),
    }
}

/// `YYYY-MM-DD` and nothing else: a day bound, which a date-time column compares by its date.
pub(super) fn date_only(value: &Value) -> Option<Date> {
    let text = value.as_str()?.trim();
    (text.len() == 10)
        .then(|| text.parse::<Date>().ok())
        .flatten()
}

fn int_of(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) => n.as_i64().or_else(|| {
            n.as_f64()
                .filter(|f| f.fract() == 0.0 && f.abs() < 9.0e15)
                .map(|f| f as i64)
        }),
        Value::String(s) => s.trim().parse().ok(),
        Value::Bool(b) => Some(i64::from(*b)),
        _ => None,
    }
}

fn float_of(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|f| f.is_finite()),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => None,
    }
}

/// Laravel's boolean casting of request input: `1`/`true`/`yes`/`on` and their opposites.
fn bool_of(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => match n.as_i64() {
            Some(1) => Some(true),
            Some(0) => Some(false),
            _ => None,
        },
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Some(true),
            "0" | "false" | "no" | "off" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn text_of(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(if *b { "1" } else { "0" }.to_string()),
        _ => None,
    }
}

fn parse_date(text: &str) -> Option<Date> {
    let text = text.trim();
    text.parse::<Date>()
        .ok()
        .or_else(|| parse_datetime(text).map(|dt| dt.date()))
}

/// `2024-01-31 10:00:00`, `2024-01-31T10:00:00`, or a day (`2024-01-31`, at midnight).
fn parse_datetime(text: &str) -> Option<DateTime> {
    let text = text.trim();
    text.parse::<DateTime>().ok().or_else(|| {
        text.parse::<Date>()
            .ok()
            .map(|d| d.to_datetime(Time::midnight()))
    })
}

/// An instant with an offset, or a civil date-time read as UTC.
fn parse_timestamp(text: &str) -> Option<Timestamp> {
    let text = text.trim();
    text.parse::<Timestamp>().ok().or_else(|| {
        parse_datetime(text)?
            .to_zoned_datetime(TimeZone::UTC)
            .ok()
            .map(|z| z.timestamp())
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn request_strings_bind_as_the_column_type() {
        let sqlite = Driver::Sqlite;
        assert_eq!(
            coerce(ColumnKind::Integer, sqlite, &json!("42")),
            Some(DbValue::BigInteger(Some(42)))
        );
        assert_eq!(coerce(ColumnKind::Integer, sqlite, &json!("abc")), None);
        assert_eq!(
            coerce(ColumnKind::Boolean, sqlite, &json!("yes")),
            Some(DbValue::Boolean(Some(true)))
        );
        assert_eq!(
            coerce(ColumnKind::Text, sqlite, &json!(7)),
            Some(DbValue::Text(Some("7".into())))
        );
        assert_eq!(coerce(ColumnKind::Text, sqlite, &json!(["a"])), None);
    }

    #[test]
    fn postgres_binds_dates_typed_and_others_as_text() {
        let day = json!("2024-01-31");
        assert!(matches!(
            coerce(ColumnKind::DateTime, Driver::Postgres, &day),
            Some(DbValue::DateTime(Some(_)))
        ));
        assert!(matches!(
            coerce(
                ColumnKind::Timestamp,
                Driver::Postgres,
                &json!("2024-01-31 10:00:00")
            ),
            Some(DbValue::Timestamp(Some(_)))
        ));
        assert!(matches!(
            coerce(ColumnKind::DateTime, Driver::Sqlite, &day),
            Some(DbValue::Text(Some(_)))
        ));
        assert!(date_only(&day).is_some());
        assert!(date_only(&json!("2024-01-31 10:00:00")).is_none());
    }

    #[test]
    fn writes_reject_values_the_column_cannot_hold() {
        assert!(coerce_write(ColumnKind::Integer, Driver::Sqlite, "n", &json!("x")).is_err());
        assert_eq!(
            coerce_write(ColumnKind::Integer, Driver::Postgres, "n", &Value::Null).unwrap(),
            DbValue::BigInteger(None)
        );
    }
}
