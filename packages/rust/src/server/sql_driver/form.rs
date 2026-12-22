//! Writes a form's values as a row: what a page's `on_submit` does with the validated data,
//! with each value bound as its column's type (as an inline edit is), so the same handler runs
//! on SQLite, PostgreSQL and MySQL. `make:tbtop-resource` writes pages on these.

use laravel::db::{Values, col};
use serde_json::{Map, Value};

use super::SqlDriver;
use super::bind::coerce_write;
use super::schema::{ColumnKind, TableSchema};
use crate::error::DriverError;
use crate::server::source::TableSource;

impl SqlDriver {
    /// Inserts `values` (a form's validated data) into `source`'s table and returns the new
    /// row's integer key. `created_at` and `updated_at` are set to now when the table has
    /// them and `values` doesn't.
    ///
    /// ```no_run
    /// # async fn example(data: serde_json::Map<String, serde_json::Value>) -> Result<(), tbtop_admin::DriverError> {
    /// use tbtop_admin::server::SqlDriver;
    ///
    /// let id = SqlDriver::new().insert("posts", &data).await?;
    /// # Ok(()) }
    /// ```
    pub async fn insert(
        &self,
        source: impl Into<TableSource>,
        values: &Map<String, Value>,
    ) -> Result<i64, DriverError> {
        let source = source.into();
        let (connection, schema) = self.resolve(&source).await?;
        let mut row = form_values(&schema, values)?;
        row = timestamps(&schema, row, values, &["created_at", "updated_at"])?;
        connection
            .table(schema.table.as_str())
            .insert_get_id(row, &schema.key)
            .await
            .map_err(super::backend)
    }

    /// Writes `values` (a form's validated data) to the row whose key is `id`, and
    /// `updated_at` when the table has it. A row outside the source's scope, or gone, is
    /// [`DriverError::RecordNotFound`].
    pub async fn update(
        &self,
        source: impl Into<TableSource>,
        id: &Value,
        values: &Map<String, Value>,
    ) -> Result<(), DriverError> {
        let source = source.into();
        let (connection, schema) = self.resolve(&source).await?;
        let target = Self::keyed(&connection, &schema, id)?;
        let mut row = form_values(&schema, values)?;
        row = timestamps(&schema, row, values, &["updated_at"])?;
        Self::write(&target, row, &schema, id).await
    }

    /// Deletes the rows whose keys are `ids` (within the source's scope) and returns how many
    /// went.
    pub async fn delete(
        &self,
        source: impl Into<TableSource>,
        ids: &[Value],
    ) -> Result<u64, DriverError> {
        let source = source.into();
        let (connection, schema) = self.resolve(&source).await?;
        let keys = Self::keys(&schema, ids)?;
        if keys.is_empty() {
            return Ok(0);
        }
        schema
            .scoped(&connection)
            .filter(col(&schema.key).is_in(keys))
            .delete()
            .await
            .map_err(super::backend)
    }

    /// Moves the rows whose keys are `ids` to the trash, as Eloquent's `SoftDeletes` does:
    /// sets `deleted_at` (and `updated_at` when the table has it) on those still live, and
    /// returns how many moved. The table needs a `deleted_at` column.
    pub async fn trash(
        &self,
        source: impl Into<TableSource>,
        ids: &[Value],
    ) -> Result<u64, DriverError> {
        let source = source.into();
        let (connection, schema) = self.resolve(&source).await?;
        let keys = Self::keys(&schema, ids)?;
        if keys.is_empty() {
            return Ok(0);
        }
        let row = timestamps(
            &schema,
            Values::new(),
            &Map::new(),
            &["deleted_at", "updated_at"],
        )?;
        schema.column("deleted_at")?;
        schema
            .scoped(&connection)
            .filter(col(&schema.key).is_in(keys) & col("deleted_at").is_null())
            .update(row)
            .await
            .map_err(super::backend)
    }

    /// The row as one of `source`'s records, as JSON (dates as the database returns them):
    /// what an edit page fills its form with. `None` when there is no such row.
    pub async fn find(
        &self,
        source: impl Into<TableSource>,
        id: &Value,
    ) -> Result<Option<Map<String, Value>>, DriverError> {
        let source = source.into();
        let (connection, schema) = self.resolve(&source).await?;
        let row = Self::keyed(&connection, &schema, id)?
            .first::<super::row::JsonRow>()
            .await
            .map_err(super::backend)?;
        Ok(row.map(|super::row::JsonRow(row)| row))
    }

    /// `ids` bound as the key column's type.
    fn keys(
        schema: &TableSchema,
        ids: &[Value],
    ) -> Result<Vec<laravel::db::Value<'static>>, DriverError> {
        let kind = schema.column(&schema.key)?;
        ids.iter()
            .map(|id| coerce_write(kind, schema.driver, &schema.key, id))
            .collect()
    }
}

/// The form's values as the table's columns: an empty string in a column that is not text
/// (an untouched number, date or picker) is NULL; a column the table lacks is an error.
fn form_values(schema: &TableSchema, values: &Map<String, Value>) -> Result<Values, DriverError> {
    let mut row = Values::new();
    for (column, value) in values {
        let kind = schema.column(column)?;
        let value = match value {
            Value::String(text) if kind != ColumnKind::Text && text.trim().is_empty() => {
                &Value::Null
            }
            other => other,
        };
        row = row.set(column, coerce_write(kind, schema.driver, column, value)?);
    }
    Ok(row)
}

fn timestamps(
    schema: &TableSchema,
    mut row: Values,
    values: &Map<String, Value>,
    columns: &[&str],
) -> Result<Values, DriverError> {
    let now = Value::String(chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string());
    for column in columns {
        if schema.columns.contains_key(*column) && !values.contains_key(*column) {
            let kind = schema.column(column)?;
            row = row.set(*column, coerce_write(kind, schema.driver, column, &now)?);
        }
    }
    Ok(row)
}
