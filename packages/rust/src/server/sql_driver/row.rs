//! Reads a result row of any shape into a JSON object, the row type Tabletop tables use.

// `database` without a backend feature compiles, but cannot read a row.
#![cfg_attr(
    not(any(
        feature = "database-sqlite",
        feature = "database-postgres",
        feature = "database-mysql",
        test
    )),
    allow(unused_imports, unused_variables)
)]

use laravel::db::sqlx::{Row as _, TypeInfo as _, ValueRef as _};
use laravel::db::{AnyRow, FromRow};
use laravel::numeric::Decimal;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, DateTime, Time};
use serde_json::{Map, Value};

use super::schema::{ColumnKind, TableSchema};

/// One row as `{column: value}`, in the order the query returned the columns.
pub(crate) struct JsonRow(pub(crate) Map<String, Value>);

/// How a cell decodes, from the type the backend reports for its value.
// Each backend produces only some of these (`Unsigned` is MySQL's).
#[cfg_attr(not(feature = "database-mysql"), allow(dead_code))]
#[derive(Debug, Clone, Copy)]
enum Native {
    Bool,
    Signed,
    Unsigned,
    Float,
    Decimal,
    Json,
    Timestamp,
    DateTime,
    Date,
    Time,
    Bytes,
    Text,
}

impl FromRow for JsonRow {
    fn from_row(row: &AnyRow) -> laravel::Result<Self> {
        let names: Vec<String> = row.column_names().into_iter().map(str::to_owned).collect();
        let mut map = Map::with_capacity(names.len());
        for (index, name) in names.into_iter().enumerate() {
            let value = match native(row, index)? {
                None => Value::Null,
                Some(kind) => decode(row, index, kind)?,
            };
            map.insert(name, value);
        }
        Ok(Self(map))
    }
}

/// The cell's decoding, or `None` for SQL NULL.
fn native(row: &AnyRow, index: usize) -> laravel::Result<Option<Native>> {
    match row {
        #[cfg(any(feature = "database-sqlite", test))]
        AnyRow::Sqlite(native_row) => {
            let raw = native_row.try_get_raw(index)?;
            if raw.is_null() {
                return Ok(None);
            }
            // SQLite reports each value's storage class.
            Ok(Some(match raw.type_info().name() {
                "INTEGER" => Native::Signed,
                "REAL" => Native::Float,
                "BLOB" => Native::Bytes,
                _ => Native::Text,
            }))
        }
        #[cfg(feature = "database-postgres")]
        AnyRow::Postgres(native_row) => {
            let raw = native_row.try_get_raw(index)?;
            if raw.is_null() {
                return Ok(None);
            }
            Ok(Some(match raw.type_info().name() {
                "BOOL" => Native::Bool,
                "INT2" | "INT4" | "INT8" | "OID" => Native::Signed,
                "FLOAT4" | "FLOAT8" => Native::Float,
                "NUMERIC" => Native::Decimal,
                "JSON" | "JSONB" => Native::Json,
                "TIMESTAMPTZ" => Native::Timestamp,
                "TIMESTAMP" => Native::DateTime,
                "DATE" => Native::Date,
                "TIME" => Native::Time,
                "BYTEA" => Native::Bytes,
                _ => Native::Text,
            }))
        }
        #[cfg(feature = "database-mysql")]
        AnyRow::MySql(native_row) => {
            let raw = native_row.try_get_raw(index)?;
            if raw.is_null() {
                return Ok(None);
            }
            Ok(Some(match raw.type_info().name() {
                name if name.contains("UNSIGNED") => Native::Unsigned,
                "BOOLEAN" => Native::Bool,
                name if name.ends_with("INT") || name == "YEAR" => Native::Signed,
                "FLOAT" | "DOUBLE" => Native::Float,
                "DECIMAL" => Native::Decimal,
                "JSON" => Native::Json,
                "TIMESTAMP" => Native::Timestamp,
                "DATETIME" => Native::DateTime,
                "DATE" => Native::Date,
                "TIME" => Native::Time,
                name if name.contains("BLOB") || name.contains("BINARY") => Native::Bytes,
                _ => Native::Text,
            }))
        }
        #[allow(unreachable_patterns)]
        _ => Err(laravel::Error::msg(
            "SqlDriver: this database backend is not enabled in tbtop-admin's features",
        )),
    }
}

fn decode(row: &AnyRow, index: usize, kind: Native) -> laravel::Result<Value> {
    Ok(match kind {
        Native::Bool => Value::Bool(row.try_get::<bool>(index)?),
        Native::Signed => Value::from(row.try_get::<i64>(index)?),
        Native::Unsigned => Value::from(row.try_get::<u64>(index)?),
        Native::Float => float(row.try_get::<f64>(index)?),
        // Exact: a decimal stays a string, as PDO returns it to Laravel.
        Native::Decimal => Value::String(row.try_get::<Decimal>(index)?.to_string()),
        Native::Json => row.try_get::<Value>(index)?,
        Native::Timestamp => Value::String(row.try_get::<Timestamp>(index)?.to_string()),
        Native::DateTime => Value::String(row.try_get::<DateTime>(index)?.to_string()),
        Native::Date => Value::String(row.try_get::<Date>(index)?.to_string()),
        Native::Time => Value::String(row.try_get::<Time>(index)?.to_string()),
        Native::Bytes => match String::from_utf8(row.try_get::<Vec<u8>>(index)?) {
            Ok(text) => Value::String(text),
            Err(bytes) => Value::from(bytes.into_bytes()),
        },
        Native::Text => Value::String(row.try_get::<String>(index)?),
    })
}

pub(super) fn float(value: f64) -> Value {
    serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number)
}

/// Gives cells the type their column declares where the backend stores another: SQLite and
/// MySQL keep booleans as `0`/`1`, and SQLite keeps JSON as text.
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
        _ => {}
    }
}
