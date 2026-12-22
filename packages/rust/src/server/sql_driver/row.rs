//! Reads a result row of any shape into a JSON object, the row type Tabletop tables use.

use laravel::db::{FromRow, Row};
use laravel::numeric::Decimal;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, Time};
use laravel::time::tz::Offset;
use serde_json::{Map, Value};

use super::schema::{ColumnKind, TableSchema};

/// One row as `{column: value}`, in the order the query returned the columns.
pub(crate) struct JsonRow(pub(crate) Map<String, Value>);

impl FromRow for JsonRow {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        let names: Vec<String> = row.column_names().into_iter().map(str::to_owned).collect();
        let mut map = Map::with_capacity(names.len());
        for (index, name) in names.into_iter().enumerate() {
            map.insert(name, cell(row, index)?);
        }
        Ok(Self(map))
    }
}

/// One cell as JSON, typed by what the backend holds.
///
/// laravel-rust 0.3 reports no column type, but each backend's decoders accept only the
/// types they can read losslessly, so the first one that accepts the cell names its type.
/// The order matters: an integer comes before `bool` (SQLite and MySQL keep booleans as
/// integers, which [`normalize`] turns back into booleans), text comes before JSON (PostgreSQL
/// reads text columns as JSON too), and a temporal comes after text (SQLite stores it as text,
/// which stays as stored).
fn cell(row: &Row, index: usize) -> laravel::Result<Value> {
    // `Option<T>` answers `None` for SQL NULL before it looks at the type.
    if matches!(row.try_get::<Option<bool>>(index), Ok(None)) {
        return Ok(Value::Null);
    }
    if let Ok(int) = row.try_get::<i64>(index) {
        return Ok(Value::from(int));
    }
    if let Ok(flag) = row.try_get::<bool>(index) {
        return Ok(Value::Bool(flag));
    }
    // MySQL's unsigned BIGINT past `i64::MAX`.
    if let Ok(int) = row.try_get::<u64>(index) {
        return Ok(Value::from(int));
    }
    if let Ok(number) = row.try_get::<f64>(index) {
        return Ok(float(number));
    }
    if let Ok(text) = row.try_get::<String>(index) {
        return Ok(Value::String(text));
    }
    // Exact: a decimal stays a string, as PDO returns it to Laravel.
    if let Ok(decimal) = row.try_get::<Decimal>(index) {
        return Ok(Value::String(decimal.to_string()));
    }
    if let Ok(instant) = row.try_get::<Timestamp>(index) {
        return Ok(Value::String(instant.to_string()));
    }
    if let Ok(date) = row.try_get::<Date>(index) {
        return Ok(Value::String(date.to_string()));
    }
    if let Ok(time) = row.try_get::<Time>(index) {
        return Ok(Value::String(time.to_string()));
    }
    let bytes = row.try_get::<Vec<u8>>(index)?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => Value::String(text),
        Err(bytes) => Value::from(bytes.into_bytes()),
    })
}

pub(super) fn float(value: f64) -> Value {
    serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number)
}

/// Gives cells the type their column declares where the backend stores another: SQLite and
/// MySQL keep booleans as `0`/`1`, SQLite keeps JSON as text, a whole decimal reads as an
/// integer and a zoneless date-time as an instant.
pub(super) fn normalize(row: &mut Map<String, Value>, schema: &TableSchema) {
    for (name, value) in row.iter_mut() {
        if let Some(kind) = schema.columns.get(name) {
            normalize_cell(*kind, value);
        }
    }
}

/// One cell of a `kind` column, as [`normalize`] gives it its declared type.
pub(super) fn normalize_cell(kind: ColumnKind, value: &mut Value) {
    match (kind, &*value) {
        (ColumnKind::Boolean, Value::Number(n)) => {
            if let Some(int) = n.as_i64() {
                *value = Value::Bool(int != 0);
            }
        }
        (ColumnKind::Json, Value::String(text)) => {
            // Text that isn't JSON stays as stored.
            if let Ok(parsed) = serde_json::from_str::<Value>(text) {
                *value = parsed;
            }
        }
        // A whole decimal reads as an integer: keep the column's string shape.
        (ColumnKind::Decimal, Value::Number(n)) => {
            *value = Value::String(n.to_string());
        }
        // A date-time without a time zone reads as a UTC instant: drop the zone again.
        (ColumnKind::DateTime, Value::String(text)) => {
            if let Ok(instant) = text.parse::<Timestamp>() {
                *value = Value::String(Offset::UTC.to_datetime(instant).to_string());
            }
        }
        _ => {}
    }
}
