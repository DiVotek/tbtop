//! Relation columns on [`SqlDriver`](super::SqlDriver): a related value is searched and
//! filtered with a correlated `exists`, sorted by a correlated scalar subquery, and loaded for
//! the page's rows with one `where key in (..)` query per relation (eager-load style).

use std::collections::HashMap;

use laravel::db::{AnyConnection, Builder, Condition, Order, Value as DbValue, col};
use serde_json::{Map, Value};

use super::backend;
use super::bind::coerce;
use super::row::{JsonRow, normalize_cell};
use super::schema::{ColumnKind, TableSchema};
use crate::dsl::SortDir;
use crate::error::DriverError;
use crate::server::relation::{RelatedField, RelationLink};

/// The related table's name inside a correlated subquery: it never collides with the
/// source's own table, even for a relation of a table to itself.
const ALIAS: &str = "tbtop_related";

/// The most keys one loading query binds, below every backend's parameter limit.
const CHUNK: usize = 1000;

/// A related value as the driver queries it: the field and the kinds of the related columns.
#[derive(Debug, Clone, Copy)]
pub(super) struct Related<'q> {
    pub(super) field: &'q RelatedField,
    /// The kind of the related column the value reads.
    pub(super) kind: ColumnKind,
    /// The kind of the related key column.
    pub(super) key_kind: ColumnKind,
}

impl Related<'_> {
    /// The related column, qualified for a correlated subquery.
    pub(super) fn column(&self) -> String {
        format!("{ALIAS}.{}", self.field.column())
    }

    /// The related rows of the outer query's current row.
    fn correlated(&self, connection: &AnyConnection, schema: &TableSchema) -> Builder {
        let link = self.field.link();
        connection
            .table(format!("{} as {ALIAS}", link.table()))
            .filter(
                col(format!("{ALIAS}.{}", link.related_key())).eq(col(format!(
                    "{}.{}",
                    schema.table,
                    link.parent_key()
                ))),
            )
    }

    /// Rows with a related row meeting `condition` (built on [`column`](Self::column)).
    pub(super) fn matches(
        &self,
        connection: &AnyConnection,
        schema: &TableSchema,
        condition: Condition,
    ) -> Condition {
        laravel::db::exists(self.correlated(connection, schema).filter(condition))
    }

    /// Orders by the related value (`(select name from forms where …) asc`), as PHP's
    /// `RelationSortResolver`.
    pub(super) fn order(
        &self,
        connection: &AnyConnection,
        schema: &TableSchema,
        dir: SortDir,
    ) -> Order {
        let value = self
            .correlated(connection, schema)
            .select([self.column()])
            .limit(1);
        match dir {
            SortDir::Asc => laravel::db::IntoExpr::into_expr(value).asc(),
            SortDir::Desc => laravel::db::IntoExpr::into_expr(value).desc(),
        }
    }
}

/// Puts each related value under its row key in `rows`: one query per relation (and per
/// [`CHUNK`] keys) selecting only the related key and the columns the table reads. A row
/// without a related row gets `null`.
pub(super) async fn load(
    connection: &AnyConnection,
    schema: &TableSchema,
    related: &[Related<'_>],
    rows: &mut [Map<String, Value>],
) -> Result<(), DriverError> {
    let mut links: Vec<&RelationLink> = Vec::new();
    for item in related {
        let link = item.field.link();
        if links.contains(&link) {
            continue;
        }
        links.push(link);
        let fields: Vec<&Related<'_>> = related.iter().filter(|r| r.field.link() == link).collect();
        let found = fetch(connection, schema, item.key_kind, &fields, rows).await?;
        for row in rows.iter_mut() {
            let target = row
                .get(link.parent_key())
                .and_then(|k| found.get(&key_text(k)));
            for field in &fields {
                let mut value = target
                    .and_then(|t| t.get(field.field.column()))
                    .cloned()
                    .unwrap_or(Value::Null);
                normalize_cell(field.kind, &mut value);
                row.insert(field.field.key().to_string(), value);
            }
        }
    }
    Ok(())
}

/// The related rows of `rows` for one relation, by the text of their related key.
async fn fetch(
    connection: &AnyConnection,
    schema: &TableSchema,
    key_kind: ColumnKind,
    fields: &[&Related<'_>],
    rows: &[Map<String, Value>],
) -> Result<HashMap<String, Map<String, Value>>, DriverError> {
    let link = fields[0].field.link();
    let mut seen = Vec::new();
    let mut keys: Vec<DbValue<'static>> = Vec::new();
    for value in rows.iter().filter_map(|row| row.get(link.parent_key())) {
        let text = key_text(value);
        if value.is_null() || seen.contains(&text) {
            continue;
        }
        seen.push(text);
        keys.extend(coerce(key_kind, schema.driver, value));
    }
    let mut columns = vec![link.related_key()];
    for field in fields {
        if !columns.contains(&field.field.column()) {
            columns.push(field.field.column());
        }
    }
    let mut found = HashMap::new();
    for chunk in keys.chunks(CHUNK) {
        let got: Vec<JsonRow> = connection
            .table(link.table())
            .select(columns.clone())
            .filter(col(link.related_key()).is_in(chunk.to_vec()))
            .order_by(col(link.related_key()).asc())
            .get()
            .await
            .map_err(backend)?;
        for JsonRow(row) in got {
            let key = row
                .get(link.related_key())
                .map(key_text)
                .unwrap_or_default();
            found.entry(key).or_insert(row);
        }
    }
    Ok(found)
}

/// A key as text, so an integer key and the same key read as text match.
fn key_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(b) => u8::from(*b).to_string(),
        other => other.to_string(),
    }
}
