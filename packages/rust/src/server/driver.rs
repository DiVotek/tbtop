use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use serde_json::{Map, Value};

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
#[derive(Debug, Clone, Default)]
pub struct TableQuery {
    pub clauses: Vec<Clause>,
    pub search_fields: Vec<String>,
    pub search_text: Option<String>,
    pub sort_field: Option<String>,
    pub sort_dir: String,
    pub page: usize,
    pub per_page: usize,
}

impl TableQuery {
    pub fn new() -> Self {
        Self {
            clauses: Vec::new(),
            search_fields: Vec::new(),
            search_text: None,
            sort_field: None,
            sort_dir: "asc".into(),
            page: 1,
            per_page: 25,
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
    async fn query(&self, source: &str, query: &TableQuery) -> Result<QueryResult, String>;

    async fn count(&self, source: &str, query: &TableQuery) -> Result<usize, String> {
        let mut q = query.clone();
        q.page = 1;
        q.per_page = usize::MAX;
        Ok(self.query(source, &q).await?.total)
    }

    async fn update_row(
        &self,
        source: &str,
        id: &Value,
        patch: &Map<String, Value>,
    ) -> Result<(), String>;

    async fn reorder(
        &self,
        source: &str,
        column: &str,
        ordered_ids: &[Value],
    ) -> Result<(), String> {
        for (idx, id) in ordered_ids.iter().enumerate() {
            let mut patch = Map::new();
            patch.insert(column.to_string(), Value::Number(((idx + 1) as u64).into()));
            self.update_row(source, id, &patch).await?;
        }
        Ok(())
    }

    async fn aggregate(
        &self,
        source: &str,
        query: &TableQuery,
        func: &str,
        field: &str,
    ) -> Result<Value, String> {
        let mut q = query.clone();
        q.page = 1;
        q.per_page = usize::MAX;
        let res = self.query(source, &q).await?;
        Ok(compute_aggregate(&res.rows, func, field))
    }

    fn key_name(&self) -> &str {
        "id"
    }
}

/// Computes `sum`, `avg`, `min`, `max`, or `count` over a slice of JSON rows.
pub fn compute_aggregate(rows: &[Map<String, Value>], func: &str, field: &str) -> Value {
    if func == "count" {
        return Value::Number((rows.len() as u64).into());
    }
    let nums: Vec<f64> = rows
        .iter()
        .filter_map(|r| r.get(field))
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
        "sum" => nums.iter().sum::<f64>(),
        "avg" => nums.iter().sum::<f64>() / (nums.len() as f64),
        "min" => nums.iter().copied().fold(f64::INFINITY, f64::min),
        "max" => nums.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        _ => return Value::Null,
    };
    if result.fract() == 0.0 {
        Value::Number((result as i64).into())
    } else {
        serde_json::Number::from_f64(result)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// Thread-safe in-memory [`QueryDriver`] keyed by table source name.
#[derive(Debug, Clone, Default)]
pub struct InMemoryDriver {
    tables: Arc<RwLock<HashMap<String, Vec<Map<String, Value>>>>>,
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
    async fn query(&self, source: &str, query: &TableQuery) -> Result<QueryResult, String> {
        let mut rows = self.all_rows(source);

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
            let desc = query.sort_dir.eq_ignore_ascii_case("desc");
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
        source: &str,
        id: &Value,
        patch: &Map<String, Value>,
    ) -> Result<(), String> {
        let mut guard = self.tables.write().expect("tables lock");
        let rows = guard
            .get_mut(source)
            .ok_or_else(|| format!("Unknown table source: {source}"))?;
        let row = rows
            .iter_mut()
            .find(|r| {
                r.get(&self.key_name)
                    .map(|k| values_match(k, id))
                    .unwrap_or(false)
            })
            .ok_or_else(|| format!("Row {id} not found in {source}"))?;
        for (k, v) in patch {
            row.insert(k.clone(), v.clone());
        }
        Ok(())
    }

    fn key_name(&self) -> &str {
        &self.key_name
    }
}
