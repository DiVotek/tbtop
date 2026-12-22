//! Table endpoints: `GET …/tables/{tbtopTable}` (`{data: TablePage}`), inline cells,
//! reorder and export.

pub(crate) mod bulk;
pub(crate) mod cells;
pub(crate) mod export;
pub(crate) mod params;
pub(crate) mod projection;

use laravel::http::{IntoResponse, Json, Response};
use laravel::routing::Params;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::dsl::TableBuilder;
use crate::error::AdminError;

use super::context::ResolvedPage;
use super::driver::{Aggregate, Clause, QueryDriver, TablePlan, TableQuery};
use super::query::QueryParams;
use super::source::TableSource;
use params::TableParams;
use projection::Projection;

#[derive(Deserialize)]
pub(crate) struct TableRoute {
    #[serde(rename = "tbtopTable")]
    pub table: String,
}

pub(crate) fn find_table(page: &ResolvedPage, name: &str) -> Result<TableBuilder, AdminError> {
    page.registry
        .table(name)
        .cloned()
        .ok_or_else(|| AdminError::not_found("Table not found."))
}

/// The table's data source.
pub(crate) fn source(table: &TableBuilder) -> &TableSource {
    table.table_source()
}

/// The driver serving `table`: its own [`TableBuilder::driver`], else the panel's.
pub(crate) fn driver<'a>(
    page: &'a ResolvedPage,
    table: &'a TableBuilder,
) -> Result<&'a dyn QueryDriver, AdminError> {
    match table.own_driver() {
        Some(driver) => Ok(driver.as_ref()),
        None => page.admin().query_driver(),
    }
}

/// Every name `table` can send its driver: what [`QueryDriver::check`] verifies when the
/// page renders.
pub(crate) fn plan(table: &TableBuilder) -> TablePlan {
    let mut plan = TablePlan::default();
    let add = |names: &mut Vec<String>, name: String| {
        if !names.contains(&name) {
            names.push(name);
        }
    };
    for column in params::columns(table).filter(|c| c.sortable) {
        add(&mut plan.sortable, column.sort_field().to_string());
    }
    if let Some((field, _)) = table.default_sort_spec() {
        add(&mut plan.sortable, params::sort_target(table, &field));
    }
    for field in table.search_fields() {
        add(&mut plan.searchable, field);
    }
    for column in params::columns(table).filter(|c| c.column_searchable) {
        add(&mut plan.searchable, column.name.clone());
    }
    plan.related = table.related_fields();
    plan
}

/// Checks each table of `page` with its driver ([`QueryDriver::check`]) before the page
/// renders: a sort, search or relation column the source cannot serve fails here, naming
/// the table, instead of answering `500` on the first click. A table without a driver is
/// left to its endpoints, which report that.
pub(crate) async fn check_tables(page: &ResolvedPage) -> Result<(), AdminError> {
    for table in page.registry.tables() {
        let Ok(driver) = driver(page, table) else {
            continue;
        };
        if let Err(err) = driver.check(source(table), &plan(table)).await {
            return Err(AdminError::internal_message(format!(
                "Table \"{}\" on page \"{}\" declares a query its source cannot run: {err}",
                table.name, page.slug
            )));
        }
    }
    Ok(())
}

/// The content locale translatable cells show: the panel's default locale when it is a
/// content locale, else the first content locale (PHP `LocaleService::defaultContentLocale`).
pub(crate) fn content_locale(page: &ResolvedPage) -> String {
    let config = &page.admin().config;
    let locales = &config.content_locales;
    if locales.contains(&config.default_locale) {
        return config.default_locale.clone();
    }
    locales.first().cloned().unwrap_or_else(|| "en".into())
}

/// `GET …/tables/{tbtopTable}` — `{data: {data, total, page, perPage, tabCounts?, summaries?}}`.
pub(crate) async fn index(
    Params(route): Params<TableRoute>,
    QueryParams(params): QueryParams<TableParams>,
    page: ResolvedPage,
) -> Result<Response, AdminError> {
    let table = find_table(&page, &route.table)?;
    let payload = rows_page(&page, &table, &params).await?;
    Ok(Json(json!({ "data": payload })).into_response())
}

/// One page of `table`'s rows under `params`: `{data, total, page, perPage, tabCounts?,
/// summaries?}`. Shared by the endpoint and the MCP `query` tool.
pub(crate) async fn rows_page(
    page: &ResolvedPage,
    table: &TableBuilder,
    params: &TableParams,
) -> Result<Map<String, Value>, AdminError> {
    let mut tq = params.to_query(table)?;
    let driver = driver(page, table)?;
    let source = source(table);
    let key = driver.key_for(source);
    tq.select = Some(table.selected_fields(key));
    let res = driver.query(source, &tq).await?;

    let summaries = summaries(driver, table, &tq, &res.rows).await;
    let locale = content_locale(page);
    let rows = Projection {
        table,
        key,
        locale: &locale,
    }
    .rows(&res.rows);
    let tab_counts = tab_counts(driver, table).await?;

    let mut payload = Map::new();
    payload.insert("data".into(), json!(rows));
    payload.insert("total".into(), json!(res.total));
    payload.insert("page".into(), json!(tq.page));
    payload.insert("perPage".into(), json!(tq.per_page));
    if !tab_counts.is_empty() {
        payload.insert("tabCounts".into(), Value::Object(tab_counts));
    }
    if !summaries.is_empty() {
        payload.insert("summaries".into(), Value::Object(summaries));
    }
    Ok(payload)
}

/// Each summarized column's values: a custom closure over the page's rows, else the driver's
/// aggregate over the whole query.
async fn summaries(
    driver: &dyn QueryDriver,
    table: &TableBuilder,
    tq: &TableQuery,
    rows: &[Map<String, Value>],
) -> Map<String, Value> {
    let mut out = Map::new();
    for col in table.value_columns().filter(|c| !c.summaries.is_empty()) {
        let mut values = Vec::new();
        for sum in &col.summaries {
            values.push(match sum.custom_fn {
                Some(ref custom) => custom(rows),
                None => {
                    summary_value(driver, source(table), tq, sum.kind.as_str(), &col.name).await
                }
            });
        }
        out.insert(col.name.clone(), Value::Array(values));
    }
    out
}

async fn tab_counts(
    driver: &dyn QueryDriver,
    table: &TableBuilder,
) -> Result<Map<String, Value>, AdminError> {
    let mut counts = Map::new();
    for tab in table.tabs.iter().filter(|t| t.show_count) {
        let mut tab_q = TableQuery::new();
        if let Some((ref field, ref value)) = tab.filter_field {
            tab_q.clauses.push(Clause::Eq {
                field: field.clone(),
                value: value.clone(),
            });
        }
        let count = driver.count(source(table), &tab_q).await?;
        counts.insert(tab.name.clone(), Value::from(count));
    }
    Ok(counts)
}

/// A summary cell: the driver's aggregate, or `null` (logged) when it cannot compute one.
async fn summary_value(
    driver: &dyn QueryDriver,
    source: &TableSource,
    query: &TableQuery,
    kind: &str,
    field: &str,
) -> Value {
    let Ok(func) = kind.parse::<Aggregate>() else {
        tracing::warn!(kind, field, "unknown summary aggregate");
        return Value::Null;
    };
    match driver.aggregate(source, query, func, field).await {
        Ok(v) => v,
        Err(err) => {
            tracing::warn!(%err, source = source.name(), field, "summary aggregate failed");
            Value::Null
        }
    }
}
