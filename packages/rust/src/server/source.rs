//! [`TableSource`]: what a table reads, handed to its [`QueryDriver`](super::QueryDriver) with
//! every call — a table name, or a `#[model]`'s table, key, connection and columns.

/// The data source of a table: its name (the database table for `SqlDriver`), and optionally
/// its key column, connection, the columns queries may name, and (with the `database`
/// feature) a scope every query starts from.
///
/// `s.table("leads")` reads `TableSource::named("leads")`; `s.table_for::<Lead>()` reads
/// [`TableSource::model::<Lead>()`](Self::model), checked by the compiler.
#[derive(Debug, Clone)]
#[must_use]
pub struct TableSource {
    name: String,
    key: Option<String>,
    connection: Option<String>,
    columns: Option<Vec<String>>,
    #[cfg(any(feature = "database", test))]
    scope: Option<laravel::db::Condition>,
}

impl TableSource {
    /// The source `name`: a table name (optionally schema-qualified, `analytics.events`) for
    /// `SqlDriver`, a collection name for `InMemoryDriver`.
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            key: None,
            connection: None,
            columns: None,
            #[cfg(any(feature = "database", test))]
            scope: None,
        }
    }

    /// The table, key, connection and columns of `#[model]` `M` (`M::META`).
    #[cfg(any(feature = "database", test))]
    pub fn model<M: laravel::model::Model>() -> Self {
        let meta = &M::META;
        let source = Self::named(meta.table)
            .key(meta.key.name())
            .columns(meta.columns.iter().map(|field| field.name));
        match meta.connection {
            Some(name) => source.connection(name),
            None => source,
        }
    }

    /// The key column rows are addressed by (the driver's `key_name` by default).
    pub fn key(mut self, column: impl Into<String>) -> Self {
        self.key = Some(column.into());
        self
    }

    /// Runs this source's queries on the named connection.
    pub fn connection(mut self, name: impl Into<String>) -> Self {
        self.connection = Some(name.into());
        self
    }

    /// Restricts the columns queries may name (filter, sort, search, write) to these; the
    /// key stays addressable. Without it every column of the table is allowed.
    pub fn columns<I, S>(mut self, columns: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.columns = Some(columns.into_iter().map(Into::into).collect());
        self
    }

    /// Limits the source to the rows matching `condition`, as a PHP table's
    /// `query(fn () => Post::query())` carries the model's scopes: listing, counts, summaries,
    /// inline edits and reorder see only those rows (e.g. `Post::deleted_at.is_null()` for a
    /// soft-deleting model). Calling it again adds to the condition. `SqlDriver` applies it;
    /// `InMemoryDriver` has no conditions and ignores it.
    #[cfg(any(feature = "database", test))]
    pub fn scope(mut self, condition: laravel::db::Condition) -> Self {
        self.scope = Some(match self.scope.take() {
            Some(existing) => existing & condition,
            None => condition,
        });
        self
    }

    /// The source's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The source's own key column, when it sets one.
    #[must_use]
    pub fn key_column(&self) -> Option<&str> {
        self.key.as_deref()
    }

    /// The connection the source names, when it names one.
    #[must_use]
    pub fn connection_name(&self) -> Option<&str> {
        self.connection.as_deref()
    }

    /// The columns queries may name, when the source restricts them.
    #[must_use]
    pub fn declared_columns(&self) -> Option<&[String]> {
        self.columns.as_deref()
    }

    /// The source's scope, when it has one.
    #[cfg(any(feature = "database", test))]
    #[must_use]
    pub fn scope_condition(&self) -> Option<&laravel::db::Condition> {
        self.scope.as_ref()
    }
}

impl From<&str> for TableSource {
    fn from(name: &str) -> Self {
        Self::named(name)
    }
}

impl From<String> for TableSource {
    fn from(name: String) -> Self {
        Self::named(name)
    }
}
