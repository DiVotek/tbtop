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
    /// tab, per-column search and filters. A column search on a column that isn't
    /// individually searchable, a filter the table doesn't declare, or a page window of `0`
    /// is a `400`, never a name handed to the driver; a sort the table doesn't allow falls
    /// back to its default sort.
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
        if let Some((field, dir)) = self.sort(table) {
            tq.sort_field = Some(field);
            tq.sort_dir = dir;
        }
        tq.clauses.extend(self.tab_clause(table)?);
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

    /// PHP `TableSortApplier`: the requested sort when it names a sortable column or the
    /// default sort's field, else the default sort. Only a declared name reaches the
    /// driver, so an unknown `sort` (a stale bookmark, a probe) is ignored, not an error.
    fn sort(&self, table: &TableBuilder) -> Option<(String, SortDir)> {
        let default = table.default_sort_spec();
        let requested = self.sort.as_deref().filter(|name| {
            columns(table).any(|c| c.sortable && c.name == *name)
                || default.as_ref().is_some_and(|(field, _)| field == name)
        });
        match requested {
            Some(name) => {
                let dir = self.dir.or(default.map(|(_, dir)| dir));
                Some((sort_target(table, name), dir.unwrap_or(SortDir::Asc)))
            }
            None => default.map(|(field, dir)| (sort_target(table, &field), dir)),
        }
    }

    /// PHP `TableQuery::resolveTab`: no `tab` (or an empty one) applies the first declared
    /// tab, as the client shows it selected; a name the table doesn't declare is a `422`.
    fn tab_clause(&self, table: &TableBuilder) -> Result<Option<Clause>, AdminError> {
        let tab = match self.tab.as_deref().filter(|name| !name.is_empty()) {
            None => table.tabs.first(),
            Some(name) => Some(table.tabs.iter().find(|t| t.name == name).ok_or_else(|| {
                AdminError::unprocessable(format!(
                    "Unknown tab \"{name}\" for table \"{}\".",
                    table.name
                ))
            })?),
        };
        Ok(tab
            .and_then(|tab| tab.filter_field.clone())
            .map(|(field, value)| Clause::Eq { field, value }))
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
pub(crate) fn columns(table: &TableBuilder) -> impl Iterator<Item = &Column> {
    table.meta_columns()
}

/// The field the query orders by to sort by `name`: its column's
/// [`sort_field`](Column::sort_field), else `name` itself.
pub(crate) fn sort_target(table: &TableBuilder, name: &str) -> String {
    columns(table)
        .find(|c| c.name == name)
        .map_or(name, Column::sort_field)
        .to_string()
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
    fn column_search_names_must_be_declared() {
        use crate::dsl::Column;
        let table = S::new().table("posts").columns([
            Column::new("title").individually_searchable(),
            Column::new("secret"),
        ]);
        let bad = |q: &str| params(q).unwrap().to_query(&table);
        assert!(bad("colSearch[title]=a").is_ok());
        assert!(matches!(
            bad("colSearch[secret]=a"),
            Err(AdminError::BadRequest(_))
        ));
    }

    #[test]
    fn an_undeclared_sort_falls_back_to_the_default_sort() {
        use crate::dsl::Column;
        let table = S::new()
            .table("posts")
            .columns([
                Column::new("title").sortable().sort_by("title_sort"),
                Column::new("secret"),
                Column::new("position").sort_by("sort_order"),
            ])
            .default_sort("position", SortDir::Desc);
        let sort = |q: &str| {
            let tq = params(q).unwrap().to_query(&table).unwrap();
            (tq.sort_field, tq.sort_dir)
        };
        let default = (Some("sort_order".to_string()), SortDir::Desc);
        // Not sortable, not a column, or not visible: the default sort, as PHP.
        assert_eq!(sort("sort=secret&dir=asc"), default);
        assert_eq!(sort("sort=password"), default);
        assert_eq!(sort(""), default);
        assert_eq!(
            sort("sort=title&dir=asc"),
            (Some("title_sort".into()), SortDir::Asc)
        );
        // Without a `dir` the default sort's direction applies.
        assert_eq!(
            sort("sort=title"),
            (Some("title_sort".into()), SortDir::Desc)
        );

        let unsorted = S::new().table("posts").columns([Column::new("title")]);
        let tq = params("sort=title").unwrap().to_query(&unsorted).unwrap();
        assert_eq!(tq.sort_field, None);
    }
}
