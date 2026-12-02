//! What [`SqlDriver`](super::SqlDriver) knows about a source's table: its real columns (read
//! from the database once and cached) and the coarse type of each, which decides how request
//! values bind.

use indexmap::IndexMap;
use laravel::db::{AnyConnection, Builder, Condition, Driver};

use crate::error::DriverError;

/// The coarse type of a column, from the type name the database reports for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ColumnKind {
    Integer,
    Float,
    Decimal,
    Boolean,
    Text,
    Json,
    Date,
    /// A date-time without a time zone (`timestamp without time zone`, MySQL `datetime`).
    DateTime,
    /// An instant (`timestamp with time zone`).
    Timestamp,
    Time,
    Uuid,
    Binary,
}

impl ColumnKind {
    /// Classifies a type name as `Schema::columns` reports it, such as `bigint`,
    /// `character varying(255)`, `tinyint(1)`, or SQLite's declared `datetime`.
    pub(super) fn from_type_name(type_name: &str) -> Self {
        let lower = type_name.trim().to_ascii_lowercase();
        // MySQL's (and Laravel's) boolean column.
        if lower.starts_with("tinyint(1)") {
            return Self::Boolean;
        }
        let base = lower
            .split(|c: char| c == '(' || c.is_ascii_whitespace())
            .next()
            .unwrap_or_default();
        match base {
            "integer" | "int" | "bigint" | "smallint" | "tinyint" | "mediumint" | "int2"
            | "int4" | "int8" | "serial" | "bigserial" | "smallserial" | "year" => Self::Integer,
            "boolean" | "bool" => Self::Boolean,
            "real" | "double" | "float" | "float4" | "float8" => Self::Float,
            "numeric" | "decimal" | "money" => Self::Decimal,
            "json" | "jsonb" => Self::Json,
            "date" => Self::Date,
            "datetime" => Self::DateTime,
            "timestamptz" => Self::Timestamp,
            "timestamp" if lower.contains("with time zone") && !lower.contains("without") => {
                Self::Timestamp
            }
            "timestamp" => Self::DateTime,
            "time" | "timetz" => Self::Time,
            "uuid" => Self::Uuid,
            "blob" | "bytea" | "binary" | "varbinary" | "longblob" | "mediumblob" | "tinyblob" => {
                Self::Binary
            }
            _ => Self::Text,
        }
    }

    pub(super) const fn is_temporal(self) -> bool {
        matches!(self, Self::Date | Self::DateTime | Self::Timestamp)
    }
}

/// One source's table as the driver queries it.
#[derive(Debug, Clone)]
pub(super) struct TableSchema {
    pub(super) source: String,
    pub(super) table: String,
    pub(super) key: String,
    pub(super) driver: Driver,
    /// The columns queries may name, in table order.
    pub(super) columns: IndexMap<String, ColumnKind>,
    /// The source's [`scope`](crate::server::TableSource::scope): every query starts from it.
    pub(super) scope: Option<Condition>,
}

impl TableSchema {
    /// The source's table on `connection`, narrowed to its scope.
    pub(super) fn scoped(&self, connection: &AnyConnection) -> Builder {
        let table = connection.table(self.table.as_str());
        match &self.scope {
            Some(scope) => table.filter(scope.clone()),
            None => table,
        }
    }

    /// The kind of `column`, or [`DriverError::Unsupported`] when the source doesn't allow it.
    ///
    /// This is the injection guard: every column name that reaches SQL — a sort, a filter, a
    /// search field, an aggregate, an update — is one of the table's real columns (and of the
    /// source's declared columns, when it declares them), and a plain identifier. The query
    /// builder quotes it on top of that.
    pub(super) fn column(&self, column: &str) -> Result<ColumnKind, DriverError> {
        if !is_identifier(column) {
            return Err(DriverError::Unsupported(format!(
                "`{column}` is not a column name (source `{}`)",
                self.source
            )));
        }
        self.columns.get(column).copied().ok_or_else(|| {
            DriverError::Unsupported(format!(
                "column `{column}` is not queryable on source `{}`",
                self.source
            ))
        })
    }
}

/// A plain SQL identifier: an ASCII letter or `_`, then letters, digits, or `_`.
pub(super) fn is_identifier(name: &str) -> bool {
    name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A table name, optionally qualified by one schema (`analytics.events`).
pub(super) fn is_table_name(name: &str) -> bool {
    let mut parts = name.split('.');
    let valid = parts.by_ref().take(2).all(is_identifier);
    valid && parts.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_type_names_of_every_backend() {
        let cases = [
            ("INTEGER", ColumnKind::Integer),
            ("bigint unsigned", ColumnKind::Integer),
            ("tinyint(1)", ColumnKind::Boolean),
            ("boolean", ColumnKind::Boolean),
            ("double precision", ColumnKind::Float),
            ("numeric(8,2)", ColumnKind::Decimal),
            ("character varying(255)", ColumnKind::Text),
            ("jsonb", ColumnKind::Json),
            ("timestamp(0) without time zone", ColumnKind::DateTime),
            ("timestamp with time zone", ColumnKind::Timestamp),
            ("datetime", ColumnKind::DateTime),
            ("date", ColumnKind::Date),
            ("interval", ColumnKind::Text),
            ("point", ColumnKind::Text),
        ];
        for (name, kind) in cases {
            assert_eq!(ColumnKind::from_type_name(name), kind, "{name}");
        }
    }

    #[test]
    fn identifiers_are_plain() {
        assert!(is_identifier("created_at"));
        assert!(!is_identifier("title; drop table posts"));
        assert!(!is_identifier("users.password"));
        assert!(!is_identifier("options->theme"));
        assert!(!is_identifier("*"));
        assert!(!is_identifier(""));
        assert!(is_table_name("analytics.events"));
        assert!(!is_table_name("a.b.c"));
        assert!(!is_table_name("posts as p"));
    }
}
