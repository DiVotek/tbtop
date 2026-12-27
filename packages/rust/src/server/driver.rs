use std::collections::HashMap;
use std::str::FromStr;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::relation::RelatedField;
use super::source::TableSource;
use crate::dsl::SortDir;
use crate::error::DriverError;

/// Filter predicate applied by a [`QueryDriver`].
#[derive(Debug, Clone)]
pub enum Clause {
    Eq { field: String, value: Value },
    In { field: String, values: Vec<Value> },
    Contains { field: String, text: String },
    Gte { field: String, value: Value },
    Lte { field: String, value: Value },
}

/// Parameters for a table query request.
#[derive(Debug, Clone)]
pub struct TableQuery {
    pub clauses: Vec<Clause>,
    pub search_fields: Vec<String>,
    pub search_text: Option<String>,
    pub sort_field: Option<String>,
    pub sort_dir: SortDir,
    pub page: usize,
    pub per_page: usize,
    /// The row fields the caller reads (the table's visible columns, its key, group column
    /// and the fields its closures declare with `uses`); `None` reads every column. A
    /// driver should select only these, so a column no table shows (a password hash) never
    /// leaves the database. A name that is not a column of the source is ignored.
    pub select: Option<Vec<String>>,
    /// The values the table reads through a relation of the source, each under its row key
    /// (`author.name`). A sort, search field or clause naming one of these keys sorts or
    /// filters by the related value; a driver loads each one into the rows it returns (when
    /// [`select`](Self::select) asks for it). Empty unless the table has
    /// `Column::related` columns, which a driver must accept in [`QueryDriver::check`].
    pub related: Vec<RelatedField>,
}

impl Default for TableQuery {
    fn default() -> Self {
        Self::new()
    }
}

impl TableQuery {
    pub fn new() -> Self {
        Self {
            clauses: Vec::new(),
            search_fields: Vec::new(),
            search_text: None,
            sort_field: None,
            sort_dir: SortDir::Asc,
            page: 1,
            per_page: 25,
            select: None,
            related: Vec::new(),
        }
    }

    /// The related value read under the row key `name`, when `name` is one.
    #[must_use]
    pub fn related_field(&self, name: &str) -> Option<&RelatedField> {
        self.related.iter().find(|field| field.key() == name)
    }
}

/// Every name a table can send its driver, checked by [`QueryDriver::check`] when a page with
/// the table renders, before any of its requests.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct TablePlan {
    /// The fields the table sorts by: its sortable columns' sort fields and its default sort.
    pub sortable: Vec<String>,
    /// The fields the table searches: table-wide and per-column search.
    pub searchable: Vec<String>,
    /// The values its relation columns read.
    pub related: Vec<RelatedField>,
}

/// Aggregate function computed over a column for a table summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Aggregate {
    Count,
    Sum,
    Avg,
    Min,
    Max,
}

impl Aggregate {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Count => "count",
            Self::Sum => "sum",
            Self::Avg => "avg",
            Self::Min => "min",
            Self::Max => "max",
        }
    }
}

/// The string is not one of `count` / `sum` / `avg` / `min` / `max`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown aggregate `{0}`")]
pub struct UnknownAggregate(pub String);

impl FromStr for Aggregate {
    type Err = UnknownAggregate;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "count" => Ok(Self::Count),
            "sum" => Ok(Self::Sum),
            "avg" => Ok(Self::Avg),
            "min" => Ok(Self::Min),
            "max" => Ok(Self::Max),
            other => Err(UnknownAggregate(other.to_string())),
        }
    }
}

/// Paginated result returned by [`QueryDriver::query`].
#[derive(Debug, Clone)]
pub struct QueryResult {
    pub rows: Vec<Map<String, Value>>,
    pub total: usize,
}

/// Host-implemented data driver for dynamic Tabletop tables (equivalent to Node's `QueryDriver`).
///
/// Laravel for Rust's `Model` trait uses compile-time typed `FromRow` projections,
/// whereas Tabletop tables have dynamic column sets, filters, inline updates, and aggregates.
/// Implement `QueryDriver` for your SQLx pool, ORM, or API — or use [`InMemoryDriver`]
/// for prototyping and contract tests.
#[async_trait]
pub trait QueryDriver: Send + Sync {
    async fn query(
        &self,
        source: &TableSource,
        query: &TableQuery,
    ) -> Result<QueryResult, DriverError>;

    /// Number of rows matching `query` (pagination ignored).
    ///
    /// The default runs [`QueryDriver::query`] for a single row and reads its `total`;
    /// override it with a `SELECT COUNT(*)` when your backend computes `total` lazily.
    async fn count(&self, source: &TableSource, query: &TableQuery) -> Result<usize, DriverError> {
        let mut q = query.clone();
        q.page = 1;
        q.per_page = 1;
        Ok(self.query(source, &q).await?.total)
    }

    async fn update_row(
        &self,
        source: &TableSource,
        id: &Value,
        patch: &Map<String, Value>,
    ) -> Result<(), DriverError>;

    /// Whether this driver can run every query `plan` names, so a misconfigured table fails
    /// when its page renders, not as a `500` on the first click on a column header.
    ///
    /// The default accepts any column name and rejects relation columns: a driver that loads
    /// [`TableQuery::related`] overrides it.
    async fn check(&self, source: &TableSource, plan: &TablePlan) -> Result<(), DriverError> {
        match plan.related.first() {
            Some(field) => Err(DriverError::Unsupported(format!(
                "relation column `{}` on `{}`: this driver does not load relations",
                field.key(),
                source.name()
            ))),
            None => Ok(()),
        }
    }

    /// Writes positions `offset + 1..=offset + n` to `column` in the given order.
    /// `offset` is the number of rows on the pages before the dragged one, so a
    /// reorder on page 2 lands after page 1's positions instead of over them.
    async fn reorder(
        &self,
        source: &TableSource,
        column: &str,
        ordered_ids: &[Value],
        offset: u64,
    ) -> Result<(), DriverError> {
        for (idx, id) in ordered_ids.iter().enumerate() {
            let mut patch = Map::new();
            patch.insert(
                column.to_string(),
                Value::Number((offset + idx as u64 + 1).into()),
            );
            self.update_row(source, id, &patch).await?;
        }
        Ok(())
    }

    /// Aggregate of `field` over every row matching `query` (pagination ignored).
    ///
    /// The default answers `count` through [`QueryDriver::count`] and reports every other
    /// function as [`DriverError::Unsupported`]: scanning a whole table in memory is not a
    /// safe default. Override it with a `SELECT SUM(..)`-style query, or opt into the
    /// in-memory fallback with [`aggregate_in_memory`] for small sources.
    async fn aggregate(
        &self,
        source: &TableSource,
        query: &TableQuery,
        func: Aggregate,
        field: &str,
    ) -> Result<Value, DriverError> {
        match func {
            Aggregate::Count => Ok(Value::from(self.count(source, query).await?)),
            other => Err(DriverError::Unsupported(format!(
                "aggregate `{}` on `{}.{field}`: implement QueryDriver::aggregate",
                other.as_str(),
                source.name()
            ))),
        }
    }

    /// The key column of every source that doesn't set its own.
    fn key_name(&self) -> &str {
        "id"
    }

    /// The record key of `source` (row ids, selections, exports by id): its
    /// [`key_column`](TableSource::key_column), else [`key_name`](Self::key_name).
    fn key_for<'a>(&'a self, source: &'a TableSource) -> &'a str {
        source.key_column().unwrap_or_else(|| self.key_name())
    }
}

/// Loads every row matching `query` and aggregates in memory. Only for small sources
/// (in-memory drivers, prototypes): it reads the whole result set.
pub async fn aggregate_in_memory(
    driver: &(impl QueryDriver + ?Sized),
    source: &TableSource,
    query: &TableQuery,
    func: Aggregate,
    field: &str,
) -> Result<Value, DriverError> {
    let total = driver.count(source, query).await?;
    let mut q = query.clone();
    q.page = 1;
    q.per_page = total.max(1);
    let res = driver.query(source, &q).await?;
    Ok(compute_aggregate(&res.rows, func, field))
}

/// Computes an [`Aggregate`] over a slice of JSON rows.
///
/// Integer inputs keep integer results for `sum`/`min`/`max` (exact, no `f64` round-trip);
/// `avg` and any float input produce a float.
pub fn compute_aggregate(rows: &[Map<String, Value>], func: Aggregate, field: &str) -> Value {
    if func == Aggregate::Count {
        return Value::from(rows.len());
    }
    let values: Vec<&Value> = rows.iter().filter_map(|r| r.get(field)).collect();
    let ints: Option<Vec<i128>> = values
        .iter()
        .map(|v| match v {
            Value::Number(n) => n.as_i64().map(i128::from).or(n.as_u64().map(i128::from)),
            Value::String(s) => s.parse::<i128>().ok(),
            _ => None,
        })
        .collect();
    if let Some(ints) = ints.filter(|v| !v.is_empty() && func != Aggregate::Avg) {
        let result = match func {
            Aggregate::Sum => ints.iter().sum::<i128>(),
            Aggregate::Min => ints.iter().copied().min().unwrap_or_default(),
            _ => ints.iter().copied().max().unwrap_or_default(),
        };
        return i64::try_from(result)
            .map(Value::from)
            .or_else(|_| u64::try_from(result).map(Value::from))
            .unwrap_or_else(|_| float_value(result as f64));
    }
    let nums: Vec<f64> = values
        .iter()
        .filter_map(|v| match v {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.parse::<f64>().ok(),
            _ => None,
        })
        .collect();
    if nums.is_empty() {
        return Value::Null;
    }
    let result = match func {
        Aggregate::Sum => nums.iter().sum::<f64>(),
        Aggregate::Avg => nums.iter().sum::<f64>() / (nums.len() as f64),
        Aggregate::Min => nums.iter().copied().fold(f64::INFINITY, f64::min),
        _ => nums.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    };
    float_value(result)
}

fn float_value(v: f64) -> Value {
    serde_json::Number::from_f64(v)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

type Row = Map<String, Value>;

/// Thread-safe in-memory [`QueryDriver`] keyed by table source name.
#[derive(Debug, Clone, Default)]
pub struct InMemoryDriver {
    tables: Arc<RwLock<HashMap<String, Vec<Row>>>>,
    key_name: String,
}

impl InMemoryDriver {
    pub fn new() -> Self {
        Self {
            tables: Arc::new(RwLock::new(HashMap::new())),
            key_name: "id".into(),
        }
    }

    pub fn with_table(self, source: impl Into<String>, rows: Vec<Map<String, Value>>) -> Self {
        self.tables
            .write()
            .expect("tables lock")
            .insert(source.into(), rows);
        self
    }

    pub fn insert_row(&self, source: &str, row: Map<String, Value>) {
        self.tables
            .write()
            .expect("tables lock")
            .entry(source.to_string())
            .or_default()
            .push(row);
    }

    pub fn delete_ids(&self, source: &str, ids: &[Value]) -> usize {
        let mut guard = self.tables.write().expect("tables lock");
        let Some(rows) = guard.get_mut(source) else {
            return 0;
        };
        let before = rows.len();
        rows.retain(|r| {
            let key = r.get(&self.key_name);
            !ids.iter()
                .any(|id| key.map(|k| values_match(k, id)).unwrap_or(false))
        });
        before - rows.len()
    }

    pub fn all_rows(&self, source: &str) -> Vec<Map<String, Value>> {
        self.tables
            .read()
            .expect("tables lock")
            .get(source)
            .cloned()
            .unwrap_or_default()
    }
}

impl InMemoryDriver {
    /// Puts each related value under its row key, before filtering, so search, clauses and
    /// sort read it like any field. A row without a related row gets `null`.
    fn load_related(&self, related: &[RelatedField], rows: &mut [Row]) {
        let tables = self.tables.read().expect("tables lock");
        for field in related {
            let link = field.link();
            let targets = tables.get(link.table()).map(Vec::as_slice).unwrap_or(&[]);
            for row in rows.iter_mut() {
                let value = row
                    .get(link.parent_key())
                    .filter(|key| !key.is_null())
                    .and_then(|key| {
                        targets.iter().find(|target| {
                            target
                                .get(link.related_key())
                                .is_some_and(|k| values_match(k, key))
                        })
                    })
                    .and_then(|target| target.get(field.column()))
                    .cloned()
                    .unwrap_or(Value::Null);
                row.insert(field.key().to_string(), value);
            }
        }
    }
}

fn values_match(a: &Value, b: &Value) -> bool {
    if a == b {
        return true;
    }
    match (a, b) {
        (Value::Number(n), Value::String(s)) | (Value::String(s), Value::Number(n)) => {
            n.to_string() == *s
        }
        (Value::Bool(b), Value::String(s)) | (Value::String(s), Value::Bool(b)) => {
            (*b && (s == "true" || s == "1")) || (!*b && (s == "false" || s == "0"))
        }
        _ => false,
    }
}

fn row_matches_clause(row: &Map<String, Value>, clause: &Clause) -> bool {
    match clause {
        Clause::Eq { field, value } => row
            .get(field)
            .map(|v| values_match(v, value))
            .unwrap_or(false),
        Clause::In { field, values } => {
            if values.is_empty() {
                return true;
            }
            row.get(field)
                .map(|v| values.iter().any(|cand| values_match(v, cand)))
                .unwrap_or(false)
        }
        Clause::Contains { field, text } => {
            let needle = text.to_lowercase();
            row.get(field)
                .map(|v| value_text(v).to_lowercase().contains(&needle))
                .unwrap_or(false)
        }
        Clause::Gte { field, value } => compare_values(row.get(field), Some(value)).is_ge(),
        Clause::Lte { field, value } => compare_values(row.get(field), Some(value)).is_le(),
    }
}

fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

fn compare_values(a: Option<&Value>, b: Option<&Value>) -> std::cmp::Ordering {
    match (a, b) {
        (None, None) | (Some(Value::Null), Some(Value::Null)) => std::cmp::Ordering::Equal,
        (None | Some(Value::Null), _) => std::cmp::Ordering::Less,
        (_, None | Some(Value::Null)) => std::cmp::Ordering::Greater,
        (Some(Value::Number(x)), Some(Value::Number(y))) => x
            .as_f64()
            .unwrap_or(0.0)
            .partial_cmp(&y.as_f64().unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal),
        (Some(x), Some(y)) => value_text(x).cmp(&value_text(y)),
    }
}

#[async_trait]
impl QueryDriver for InMemoryDriver {
    async fn query(
        &self,
        source: &TableSource,
        query: &TableQuery,
    ) -> Result<QueryResult, DriverError> {
        let mut rows = self.all_rows(source.name());
        self.load_related(&query.related, &mut rows);

        // Apply clauses
        rows.retain(|r| query.clauses.iter().all(|c| row_matches_clause(r, c)));

        // Apply table-wide search
        if let Some(ref text) = query.search_text {
            let needle = text.trim().to_lowercase();
            if !needle.is_empty() && !query.search_fields.is_empty() {
                rows.retain(|r| {
                    query.search_fields.iter().any(|field| {
                        r.get(field)
                            .map(|v| value_text(v).to_lowercase().contains(&needle))
                            .unwrap_or(false)
                    })
                });
            }
        }

        // Apply sort
        if let Some(ref field) = query.sort_field {
            let desc = query.sort_dir == SortDir::Desc;
            rows.sort_by(|a, b| {
                let ord = compare_values(a.get(field), b.get(field));
                if desc { ord.reverse() } else { ord }
            });
        }

        let total = rows.len();
        let page = query.page.max(1);
        let per_page = query.per_page.max(1);
        let start = (page - 1).saturating_mul(per_page);
        let paged = if start >= total {
            Vec::new()
        } else {
            rows.into_iter().skip(start).take(per_page).collect()
        };

        Ok(QueryResult { rows: paged, total })
    }

    async fn update_row(
        &self,
        source: &TableSource,
        id: &Value,
        patch: &Map<String, Value>,
    ) -> Result<(), DriverError> {
        let key = self.key_for(source);
        let mut guard = self.tables.write().expect("tables lock");
        let rows = guard
            .get_mut(source.name())
            .ok_or_else(|| DriverError::UnknownSource(source.name().to_string()))?;
        let row = rows
            .iter_mut()
            .find(|r| r.get(key).map(|k| values_match(k, id)).unwrap_or(false))
            .ok_or_else(|| DriverError::record_not_found(source.name(), id))?;
        for (k, v) in patch {
            row.insert(k.clone(), v.clone());
        }
        Ok(())
    }

    async fn aggregate(
        &self,
        source: &TableSource,
        query: &TableQuery,
        func: Aggregate,
        field: &str,
    ) -> Result<Value, DriverError> {
        aggregate_in_memory(self, source, query, func, field).await
    }

    /// Relation columns read collections of this driver: each related table must be one.
    async fn check(&self, _source: &TableSource, plan: &TablePlan) -> Result<(), DriverError> {
        let tables = self.tables.read().expect("tables lock");
        match plan
            .related
            .iter()
            .find(|field| !tables.contains_key(field.link().table()))
        {
            Some(field) => Err(DriverError::UnknownSource(field.link().table().to_string())),
            None => Ok(()),
        }
    }

    fn key_name(&self) -> &str {
        &self.key_name
    }
}
