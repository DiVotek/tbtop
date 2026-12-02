//! The table endpoints' query string, typed (`page`, `perPage`, `sort`, `dir`, `search`,
//! `tab`, `filters[…]`, `colSearch[…]`), and its translation into a [`TableQuery`].

use indexmap::IndexMap;
use serde::Deserialize;
use serde_json::Value;

use crate::dsl::{Column, SortDir, TableBuilder};
use crate::error::AdminError;
use crate::server::driver::{Clause, TableQuery};
use crate::server::query::text;

/// `GET …/tables/{table}` parameters, as the client's `tableQueryParams` sends them.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TableParams {
    #[serde(default, deserialize_with = "text::opt_number")]
    pub page: Option<usize>,
    #[serde(default, deserialize_with = "text::opt_number")]
    pub per_page: Option<usize>,
    pub sort: Option<String>,
    pub dir: Option<SortDir>,
    pub search: Option<String>,
    pub tab: Option<String>,
    #[serde(default)]
    pub filters: IndexMap<String, FilterValue>,
    #[serde(default)]
    pub col_search: IndexMap<String, String>,
}

/// One filter's value: `filters[f]=a,b`, `filters[f][0]=a`, or `filters[f][from]=…&[to]=…`.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum FilterValue {
    One(String),
    Many(Vec<String>),
    Range {
        from: Option<String>,
        to: Option<String>,
    },
}

impl TableParams {
    /// The query for `table`: search, sort (or the table's default), pagination, the active
    /// tab, per-column search and filters. A sort on a column that isn't sortable, a column
    /// search on one that isn't individually searchable, a filter the table doesn't declare,
    /// or a page window of `0` is a `400`, never a name handed to the driver.
    pub(crate) fn to_query(&self, table: &TableBuilder) -> Result<TableQuery, AdminError> {
        let mut tq = TableQuery::new();
        tq.search_fields = table.search_fields();
        tq.related = table.related_fields();
        tq.search_text = self.search.clone();
        tq.page = positive("page", self.page.unwrap_or(1))?;
        tq.per_page = positive(
            "perPage",
            self.per_page
                .unwrap_or_else(|| usize::try_from(table.default_per_page()).unwrap_or(usize::MAX)),
        )?;
        let default_sort = table.default_sort_spec();
        match (&self.sort, default_sort) {
            (Some(field), default) => {
                let column = columns(table).find(|c| c.sortable && &c.name == field);
                let is_default = default.is_some_and(|(f, _)| &f == field);
                tq.sort_field = Some(match column {
                    Some(column) => column.sort_field().to_string(),
                    None if is_default => field.clone(),
                    None => return Err(unknown("sortable column", field, table)),
                });
                tq.sort_dir = self.dir.unwrap_or(SortDir::Asc);
            }
            (None, Some((field, dir))) => {
                tq.sort_field = Some(field);
                tq.sort_dir = dir;
            }
            (None, None) => {}
        }
        tq.clauses.extend(self.tab_clause(table));
        for (col, text) in &self.col_search {
            if !columns(table).any(|c| c.column_searchable && &c.name == col) {
                return Err(unknown("searchable column", col, table));
            }
            tq.clauses.push(Clause::Contains {
                field: col.clone(),
                text: text.clone(),
            });
        }
        for (name, value) in &self.filters {
            if !table.filters.iter().any(|f| f.name() == name) {
                return Err(unknown("filter", name, table));
            }
            tq.clauses.extend(value.clauses(name));
        }
        Ok(tq)
    }

    fn tab_clause(&self, table: &TableBuilder) -> Option<Clause> {
        let active = self.tab.as_deref()?;
        let tab = table.tabs.iter().find(|t| t.name == active)?;
        let (field, value) = tab.filter_field.clone()?;
        Some(Clause::Eq { field, value })
    }
}

impl FilterValue {
    fn clauses(&self, field: &str) -> Vec<Clause> {
        let field = field.to_string();
        let one_of = |values: Vec<String>| Clause::In {
            field: field.clone(),
            values: values
                .into_iter()
                .map(|v| Value::String(v.trim().to_string()))
                .collect(),
        };
        match self {
            Self::One(v) => vec![one_of(v.split(',').map(String::from).collect())],
            Self::Many(vs) => vec![one_of(vs.clone())],
            Self::Range { from, to } => {
                let bound = |v: &Option<String>| v.clone().map(Value::String);
                let mut clauses = Vec::new();
                if let Some(value) = bound(from) {
                    clauses.push(Clause::Gte {
                        field: field.clone(),
                        value,
                    });
                }
                if let Some(value) = bound(to) {
                    clauses.push(Clause::Lte {
                        field: field.clone(),
                        value,
                    });
                }
                clauses
            }
        }
    }
}

/// Every visible column of the table, group columns' children included: a hidden column
/// cannot be probed through sort or search.
fn columns(table: &TableBuilder) -> impl Iterator<Item = &Column> {
    table.meta_columns()
}

fn unknown(what: &str, name: &str, table: &TableBuilder) -> AdminError {
    AdminError::bad_request(format!(
        "Unknown {what} \"{name}\" for table \"{}\".",
        table.name
    ))
}

fn positive(name: &str, n: usize) -> Result<usize, AdminError> {
    if n == 0 {
        return Err(AdminError::bad_request(format!(
            "Invalid query string: `{name}` must be at least 1"
        )));
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsl::S;
    use crate::server::query::parse;

    fn params(query: &str) -> Result<TableParams, serde_json::Error> {
        serde_json::from_value(parse(query))
    }

    #[test]
    fn typed_params_reject_malformed_values() {
        assert!(params("page=abc").is_err());
        assert!(params("dir=sideways").is_err());
        let ok = params("page=2&perPage=5&sort=title&dir=desc").unwrap();
        assert_eq!(ok.page, Some(2));
        assert_eq!(ok.dir, Some(SortDir::Desc));
    }

    #[test]
    fn only_declared_filters_are_accepted() {
        let s = S::new();
        let table = s.table("posts").filters([s.in_filter("status")]);
        let known = params("filters[status]=a,b")
            .unwrap()
            .to_query(&table)
            .unwrap();
        assert!(matches!(&known.clauses[0], Clause::In { values, .. } if values.len() == 2));
        let unknown = params("filters[secret]=1").unwrap().to_query(&table);
        assert!(matches!(unknown, Err(AdminError::BadRequest(_))));
    }

    #[test]
    fn sort_and_column_search_names_must_be_declared() {
        use crate::dsl::Column;
        let table = S::new().table("posts").columns([
            Column::new("title").sortable().individually_searchable(),
            Column::new("secret"),
        ]);
        let bad = |q: &str| params(q).unwrap().to_query(&table);
        assert!(bad("sort=title&colSearch[title]=a").is_ok());
        assert!(matches!(bad("sort=secret"), Err(AdminError::BadRequest(_))));
        assert!(matches!(
            bad("colSearch[secret]=a"),
            Err(AdminError::BadRequest(_))
        ));
    }
}
