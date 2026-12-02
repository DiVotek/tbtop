//! [`SqlDriver`]: a [`QueryDriver`] on Laravel for Rust's database layer, so a host serves
//! tables, filters, search, sorting, summaries, inline edits, reorder, export and
//! `unique`/`exists` validation from its database without writing a driver — the role Eloquent
//! plays for the PHP package.
//!
//! Enabled by the `database` feature plus one backend feature (`database-sqlite`,
//! `database-postgres`, `database-mysql`), which forward to `laravel-rust`'s.

mod bind;
pub(crate) mod row;
mod schema;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};

use async_trait::async_trait;
use indexmap::IndexMap;
use laravel::db::{self, AnyConnection, Builder, Condition, Value as DbValue, Values, col};
use serde_json::{Map, Value};

use self::bind::{coerce, coerce_write, date_only};
use self::row::{JsonRow, float, normalize};
use self::schema::{ColumnKind, TableSchema, is_identifier, is_table_name};
use super::driver::{Aggregate, Clause, QueryDriver, QueryResult, TableQuery};
use super::source::TableSource;
use crate::dsl::SortDir;
use crate::error::DriverError;

/// Where a query runs.
#[derive(Debug, Clone)]
enum ConnectionRef {
    /// The application's default connection, resolved per query (so `db::using_connection`
    /// and open transactions apply).
    Default,
    Named(String),
    Handle(AnyConnection),
}

impl ConnectionRef {
    fn resolve(&self) -> Result<AnyConnection, DriverError> {
        match self {
            Self::Default => db::default_connection().map_err(backend),
            Self::Named(name) => db::connection(name).map_err(backend),
            Self::Handle(connection) => Ok(connection.clone()),
        }
    }
}

/// A table's real columns and their kinds, per connection and table, in table order.
type SchemaCache = Arc<RwLock<HashMap<String, Arc<IndexMap<String, ColumnKind>>>>>;

/// A [`QueryDriver`] on Laravel for Rust's query builder (`db::table`).
///
/// Each call carries the table's [`TableSource`]: its name is the table, and
/// `s.table_for::<Post>()` adds `Post`'s key, connection and columns. On first use the driver
/// reads the table's columns from the database and caches them: every column name a query
/// carries (sort, filter, search, aggregate, update) must be one of them, a plain identifier,
/// and declared by the source when it declares columns — anything else is rejected with
/// [`DriverError::Unsupported`] before SQL is built.
///
/// ```no_run
/// use tbtop_admin::server::SqlDriver;
///
/// let driver = SqlDriver::new(); // the app's default connection, one driver for every table
/// ```
#[derive(Debug, Clone)]
#[must_use]
pub struct SqlDriver {
    connection: ConnectionRef,
    key_name: String,
    schemas: SchemaCache,
}

impl Default for SqlDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl SqlDriver {
    /// A driver on the application's default connection.
    pub fn new() -> Self {
        Self {
            connection: ConnectionRef::Default,
            key_name: "id".into(),
            schemas: SchemaCache::default(),
        }
    }

    /// A driver on the connection registered as `name`.
    pub fn connection(name: impl Into<String>) -> Self {
        Self {
            connection: ConnectionRef::Named(name.into()),
            ..Self::new()
        }
    }

    /// A driver on this connection handle (one from `DatabaseManager::connect`, a test database).
    pub fn on(connection: AnyConnection) -> Self {
        Self {
            connection: ConnectionRef::Handle(connection),
            ..Self::new()
        }
    }

    /// The key column of every source that doesn't set its own (`id` by default).
    pub fn key_name(mut self, column: impl Into<String>) -> Self {
        self.key_name = column.into();
        self
    }

    /// Forgets the cached table columns, after a migration changed them at run time.
    pub fn forget_schemas(&self) {
        self.schemas
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// The connection and table schema behind `source`.
    async fn resolve(
        &self,
        source: &TableSource,
    ) -> Result<(AnyConnection, TableSchema), DriverError> {
        let table = source.name();
        if !is_table_name(table) {
            return Err(DriverError::UnknownSource(table.to_string()));
        }
        let connection = match source.connection_name() {
            Some(name) => ConnectionRef::Named(name.to_string()).resolve()?,
            None => self.connection.resolve()?,
        };
        let columns = self.columns(&connection, table).await?;
        let key = self.key_for(source).to_string();
        let declared = |name: &str| {
            source
                .declared_columns()
                .is_none_or(|columns| name == key || columns.iter().any(|c| c == name))
        };
        let columns = columns
            .iter()
            .filter(|(name, _)| declared(name))
            .map(|(name, kind)| (name.clone(), *kind))
            .collect();
        let schema = TableSchema {
            source: table.to_string(),
            table: table.to_string(),
            key,
            driver: connection.driver(),
            columns,
            scope: source.scope_condition().cloned(),
        };
        Ok((connection, schema))
    }

    /// The real columns of `table` on `connection`, read once and cached.
    async fn columns(
        &self,
        connection: &AnyConnection,
        table: &str,
    ) -> Result<Arc<IndexMap<String, ColumnKind>>, DriverError> {
        let cache_key = format!("{}\u{0}{table}", connection.name());
        let cached = self
            .schemas
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&cache_key)
            .cloned();
        if let Some(columns) = cached {
            return Ok(columns);
        }
        let found = connection.schema().columns(table).await.map_err(backend)?;
        if found.is_empty() {
            return Err(DriverError::UnknownSource(table.to_string()));
        }
        let columns: IndexMap<String, ColumnKind> = found
            .into_iter()
            .filter(|column| is_identifier(&column.name))
            .map(|column| {
                let kind = ColumnKind::from_type_name(&column.type_name);
                (column.name, kind)
            })
            .collect();
        let columns = Arc::new(columns);
        self.schemas
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(cache_key, Arc::clone(&columns));
        Ok(columns)
    }

    /// `query`'s clauses and search on the source's table; no order, no window.
    fn filtered(
        connection: &AnyConnection,
        schema: &TableSchema,
        query: &TableQuery,
    ) -> Result<Builder, DriverError> {
        let mut builder = schema.scoped(connection);
        for clause in &query.clauses {
            if let Some(condition) = condition(schema, clause)? {
                builder = builder.filter(condition);
            }
        }
        let text = query
            .search_text
            .as_deref()
            .map(str::trim)
            .unwrap_or_default();
        if !text.is_empty() && !query.search_fields.is_empty() {
            let mut any = Vec::with_capacity(query.search_fields.len());
            for field in &query.search_fields {
                schema.column(field)?;
                any.push(col(field).contains(text));
            }
            builder = builder.filter(db::any(any));
        }
        Ok(builder)
    }

    /// The row `id` addresses, or [`DriverError::RecordNotFound`] when no row can have that key.
    fn keyed(
        connection: &AnyConnection,
        schema: &TableSchema,
        id: &Value,
    ) -> Result<Builder, DriverError> {
        let kind = schema.column(&schema.key)?;
        let key = coerce(kind, schema.driver, id)
            .ok_or_else(|| DriverError::record_not_found(&schema.source, id))?;
        Ok(schema.scoped(connection).filter(col(&schema.key).eq(key)))
    }

    async fn write(
        target: &Builder,
        values: Values,
        schema: &TableSchema,
        id: &Value,
    ) -> Result<(), DriverError> {
        let affected = target.update(values).await.map_err(backend)?;
        // MySQL counts only changed rows, so 0 can still mean "found, unchanged".
        if affected == 0 && !target.exists().await.map_err(backend)? {
            return Err(DriverError::record_not_found(&schema.source, id));
        }
        Ok(())
    }
}

#[async_trait]
impl QueryDriver for SqlDriver {
    async fn query(
        &self,
        source: &TableSource,
        query: &TableQuery,
    ) -> Result<QueryResult, DriverError> {
        let (connection, schema) = self.resolve(source).await?;
        let base = Self::filtered(&connection, &schema, query)?;
        let mut rows = base.clone();
        if let Some(field) = &query.sort_field {
            schema.column(field)?;
            rows = rows.order_by(match query.sort_dir {
                SortDir::Asc => col(field).asc(),
                SortDir::Desc => col(field).desc(),
            });
        }
        // A stable order, so a page boundary never repeats or skips a row.
        if query.sort_field.as_deref() != Some(schema.key.as_str())
            && schema.columns.contains_key(&schema.key)
        {
            rows = rows.order_by(col(&schema.key).asc());
        }
        let per_page = query.per_page.max(1);
        let offset = (query.page.max(1) - 1).saturating_mul(per_page);
        let total = base.count().await.map_err(backend)?;
        // Only the columns the caller reads leave the database, and only the source's: a
        // column no table shows (a password hash) stays out of the rows.
        let selected: Vec<&str> = schema
            .columns
            .keys()
            .map(String::as_str)
            .filter(|name| {
                *name == schema.key
                    || query
                        .select
                        .as_ref()
                        .is_none_or(|wanted| wanted.iter().any(|w| w == name))
            })
            .collect();
        let found: Vec<JsonRow> = rows
            .select(selected)
            .limit(per_page as u64)
            .offset(offset as u64)
            .get()
            .await
            .map_err(backend)?;
        let rows = found
            .into_iter()
            .map(|JsonRow(mut row)| {
                normalize(&mut row, &schema);
                row
            })
            .collect();
        Ok(QueryResult {
            rows,
            total: usize::try_from(total).map_err(DriverError::backend)?,
        })
    }

    async fn count(&self, source: &TableSource, query: &TableQuery) -> Result<usize, DriverError> {
        let (connection, schema) = self.resolve(source).await?;
        let total = Self::filtered(&connection, &schema, query)?
            .count()
            .await
            .map_err(backend)?;
        usize::try_from(total).map_err(DriverError::backend)
    }

    async fn update_row(
        &self,
        source: &TableSource,
        id: &Value,
        patch: &Map<String, Value>,
    ) -> Result<(), DriverError> {
        let (connection, schema) = self.resolve(source).await?;
        let target = Self::keyed(&connection, &schema, id)?;
        let mut values = Values::new();
        for (column, value) in patch {
            let kind = schema.column(column)?;
            values = values.set(column, coerce_write(kind, schema.driver, column, value)?);
        }
        if patch.is_empty() {
            return match target.exists().await.map_err(backend)? {
                true => Ok(()),
                false => Err(DriverError::record_not_found(source.name(), id)),
            };
        }
        Self::write(&target, values, &schema, id).await
    }

    /// Writes positions `1..=n` in one transaction: a missing id rolls every write back.
    async fn reorder(
        &self,
        source: &TableSource,
        column: &str,
        ordered_ids: &[Value],
    ) -> Result<(), DriverError> {
        let (connection, schema) = self.resolve(source).await?;
        let kind = schema.column(column)?;
        let mut writes = Vec::with_capacity(ordered_ids.len());
        for (index, id) in ordered_ids.iter().enumerate() {
            let position = Value::from(index + 1);
            let value = coerce_write(kind, schema.driver, column, &position)?;
            writes.push((Self::keyed(&connection, &schema, id)?, value, id));
        }
        let mut failure = None;
        let committed = connection
            .transaction(async |_tx| {
                for (target, value, id) in &writes {
                    let values = Values::new().set(column, value.clone());
                    if let Err(error) = Self::write(target, values, &schema, id).await {
                        failure = Some(error);
                        return Err(laravel::Error::msg("reorder rolled back"));
                    }
                }
                Ok(())
            })
            .await;
        match failure {
            Some(error) => Err(error),
            None => committed.map_err(backend),
        }
    }

    /// `COUNT(*)`, or `SUM`/`AVG`/`MIN`/`MAX` of `field` in SQL. `sum`/`avg` come back as
    /// numbers (PostgreSQL and MySQL return them as decimals); `min`/`max` keep the column's
    /// own representation. Over no rows they are `null`.
    async fn aggregate(
        &self,
        source: &TableSource,
        query: &TableQuery,
        func: Aggregate,
        field: &str,
    ) -> Result<Value, DriverError> {
        if func == Aggregate::Count {
            return Ok(Value::from(self.count(source, query).await?));
        }
        let (connection, schema) = self.resolve(source).await?;
        schema.column(field)?;
        let expr = match func {
            Aggregate::Sum => col(field).sum(),
            Aggregate::Avg => col(field).avg(),
            Aggregate::Min => col(field).min(),
            Aggregate::Max => col(field).max(),
            other => {
                return Err(DriverError::Unsupported(format!(
                    "aggregate `{}`",
                    other.as_str()
                )));
            }
        };
        let row: Option<JsonRow> = Self::filtered(&connection, &schema, query)?
            .select([expr.alias("aggregate")])
            .first()
            .await
            .map_err(backend)?;
        let value = row
            .and_then(|JsonRow(mut row)| row.remove("aggregate"))
            .unwrap_or(Value::Null);
        Ok(match (func, value) {
            (Aggregate::Sum | Aggregate::Avg, Value::String(text)) => numeric(&text),
            (_, value) => value,
        })
    }

    fn key_name(&self) -> &str {
        &self.key_name
    }
}

/// One [`Clause`] as a builder condition; `None` when it filters nothing.
fn condition(schema: &TableSchema, clause: &Clause) -> Result<Option<Condition>, DriverError> {
    let driver = schema.driver;
    Ok(match clause {
        Clause::Eq { field, value } => {
            let kind = schema.column(field)?;
            Some(match value {
                Value::Null => col(field).is_null(),
                value => coerce(kind, driver, value).map_or_else(never, |v| col(field).eq(v)),
            })
        }
        Clause::In { field, values } => {
            let kind = schema.column(field)?;
            in_condition(field, kind, driver, values)
        }
        Clause::Contains { field, text } => {
            schema.column(field)?;
            Some(col(field).contains(text))
        }
        Clause::Gte { field, value } => {
            let kind = schema.column(field)?;
            (!value.is_null())
                .then(|| coerce(kind, driver, value).map_or_else(never, |v| col(field).ge(v)))
        }
        Clause::Lte { field, value } => {
            let kind = schema.column(field)?;
            // A day bound on a date-time column keeps that whole day, as Laravel's `whereDate`.
            let day = kind
                .is_temporal()
                .then(|| date_only(value))
                .flatten()
                .filter(|_| kind != ColumnKind::Date);
            match day {
                Some(day) => Some(col(field).date().le(day_value(day, driver))),
                None => (!value.is_null())
                    .then(|| coerce(kind, driver, value).map_or_else(never, |v| col(field).le(v))),
            }
        }
    })
}

/// `field IN (..)`, with a `null` in the list matching NULL cells; an empty list filters nothing.
fn in_condition(
    field: &str,
    kind: ColumnKind,
    driver: db::Driver,
    values: &[Value],
) -> Option<Condition> {
    if values.is_empty() {
        return None;
    }
    let nulls = values.iter().any(Value::is_null);
    let bound: Vec<DbValue<'static>> = values
        .iter()
        .filter(|value| !value.is_null())
        .filter_map(|value| coerce(kind, driver, value))
        .collect();
    Some(match (nulls, bound.is_empty()) {
        (false, true) => never(),
        (false, false) => col(field).is_in(bound),
        (true, true) => col(field).is_null(),
        (true, false) => col(field).is_null() | col(field).is_in(bound),
    })
}

/// A day as `date(column)` compares to it: a `date` on PostgreSQL, `YYYY-MM-DD` text elsewhere.
fn day_value(day: laravel::time::civil::Date, driver: db::Driver) -> DbValue<'static> {
    match driver {
        db::Driver::Postgres => DbValue::Date(Some(day)),
        _ => DbValue::Text(Some(day.to_string().into())),
    }
}

/// A condition no row meets: a value its column can never hold.
fn never() -> Condition {
    db::raw!("1 = 0").into()
}

fn numeric(text: &str) -> Value {
    text.parse::<i64>()
        .map(Value::from)
        .or_else(|_| text.parse::<f64>().map(float))
        .unwrap_or_else(|_| Value::String(text.to_string()))
}

fn backend(error: laravel::Error) -> DriverError {
    DriverError::Backend(error.into())
}
