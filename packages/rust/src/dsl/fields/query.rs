//! Database-backed option lists: `.query()` on `select` / `relation` (PHP parity with
//! `->query(fn () => Country::query())->labelKey('name')`).
//!
//! The field stores the host's query as an [`OptionRowsFn`]: the endpoint adds the search,
//! the cap and the key lookup to it, runs it, and maps the rows to options through the
//! field's [`OptionKeys`].

// Without `database` no query can be set, so the lookup and its settings go unread.
#![cfg_attr(not(any(feature = "database", test)), allow(dead_code))]

use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::{Map, Value};

use crate::error::AdminError;

/// The label column when none is set (as PHP's `getLabelKey()`).
pub(crate) const DEFAULT_LABEL_KEY: &str = "name";
/// The value column when none is set.
pub(crate) const DEFAULT_VALUE_KEY: &str = "id";
/// Rows a search returns when the field sets no cap (PHP's `RelationSearchLimit`).
pub(crate) const DEFAULT_SEARCH_LIMIT: u64 = 50;

/// The columns a database-backed option list reads, and its search cap. Server-only.
#[derive(Debug, Clone, Default)]
pub(crate) struct OptionKeys {
    pub(crate) label_key: Option<String>,
    pub(crate) value_key: Option<String>,
    pub(crate) search_limit: Option<u64>,
}

impl OptionKeys {
    pub(crate) fn label_key(&self) -> &str {
        self.label_key.as_deref().unwrap_or(DEFAULT_LABEL_KEY)
    }

    pub(crate) fn value_key(&self) -> &str {
        self.value_key.as_deref().unwrap_or(DEFAULT_VALUE_KEY)
    }

    pub(crate) fn search_limit(&self) -> u64 {
        self.search_limit
            .filter(|limit| *limit > 0)
            .unwrap_or(DEFAULT_SEARCH_LIMIT)
    }
}

/// What an options request reads from the host's query.
#[derive(Debug, Clone)]
pub(crate) enum OptionsLookup {
    /// Rows whose label contains `text` (all rows when empty), capped, ordered by label.
    Search { text: String },
    /// The rows whose value is one of these (saved values being resolved).
    Keys(Vec<Value>),
}

/// Runs the host's query for one request: `(deps, lookup, keys)` -> rows.
pub(crate) type OptionRowsFn = Arc<
    dyn Fn(
            &Map<String, Value>,
            &OptionsLookup,
            &OptionKeys,
        ) -> BoxFuture<'static, Result<Vec<Map<String, Value>>, AdminError>>
        + Send
        + Sync,
>;

#[cfg(any(feature = "database", test))]
mod database {
    use laravel::db::{Builder, Value as DbValue, col};
    use serde_json::{Map, Value};

    use super::{OptionKeys, OptionRowsFn, OptionsLookup};
    use crate::dsl::fields::{FieldBuilder, HasAsyncOptions, kind};
    use crate::server::sql_driver::row::JsonRow;

    impl OptionsLookup {
        /// `query` narrowed to this lookup.
        fn apply<M>(&self, query: Builder<M>, keys: &OptionKeys) -> Builder<M> {
            match self {
                Self::Search { text } => {
                    let label = keys.label_key();
                    let text = text.trim();
                    query
                        .when(!text.is_empty(), |q| q.filter(col(label).contains(text)))
                        .order_by(col(label).asc())
                        .limit(keys.search_limit())
                }
                Self::Keys(values) => {
                    let values: Vec<DbValue<'static>> =
                        values.iter().filter_map(key_value).collect();
                    query.filter(col(keys.value_key()).is_in(values))
                }
            }
        }
    }

    /// A saved value as a query binding: integers (and their canonical text) bind as
    /// integers, other text as text; anything else matches no row.
    fn key_value(value: &Value) -> Option<DbValue<'static>> {
        let integer = |n: i64| -> DbValue<'static> { n.into() };
        match value {
            Value::Number(n) => n.as_i64().map(integer),
            Value::String(text) => Some(match text.parse::<i64>() {
                Ok(n) if n.to_string() == *text => integer(n),
                _ => {
                    let owned: String = text.clone();
                    owned.into()
                }
            }),
            _ => None,
        }
    }

    impl<K: HasAsyncOptions> FieldBuilder<K> {
        /// Options from a database query: `deps` (the `depends_on()` values) -> an unexecuted
        /// query, a model's (`Country::query()`) or a table's (`db::table("countries")`). The
        /// endpoint adds the search on [`label_key`](FieldBuilder::label_key) (`contains`),
        /// the order by label, the [`search_limit`](Self::search_limit), runs it, and maps
        /// each row to `{value: row[value_key], label: row[label_key]}`. Saved values resolve
        /// through the same query, by [`value_key`](Self::value_key).
        ///
        /// ```no_run
        /// use laravel::db::{self, col};
        /// use tbtop_admin::prelude::*;
        ///
        /// let s = S::new();
        /// let country = s
        ///     .relation("country_id")
        ///     .query(|_deps| db::table("countries").filter(col("active").eq(true)))
        ///     .label_key("name")
        ///     .searchable();
        /// ```
        pub fn query<M: 'static>(
            mut self,
            f: impl Fn(&Map<String, Value>) -> Builder<M> + Send + Sync + 'static,
        ) -> Self {
            let rows: OptionRowsFn = std::sync::Arc::new(move |deps, lookup, keys| {
                let query = lookup.apply(f(deps), keys).into_query();
                Box::pin(async move {
                    let rows = query.select_as::<JsonRow>().await?;
                    Ok(rows.into_iter().map(|JsonRow(row)| row).collect())
                })
            });
            self.options_rows = Some(rows);
            self.options_query = None;
            self.options_load = None;
            self.fetched_options()
        }

        /// The column whose value an option stores (default `id`): set it when the query's
        /// key column has another name.
        pub fn value_key(mut self, column: impl Into<String>) -> Self {
            self.option_keys.value_key = Some(column.into());
            self
        }

        /// Caps how many rows a search returns (default 50). Server-only.
        pub fn search_limit(mut self, max: u64) -> Self {
            self.option_keys.search_limit = Some(max);
            self
        }
    }

    impl FieldBuilder<kind::Select> {
        /// The column an option's label comes from with [`query`](Self::query) (default
        /// `name`). Server-only for `select`.
        pub fn label_key(mut self, column: impl Into<String>) -> Self {
            self.option_keys.label_key = Some(column.into());
            self
        }
    }
}
