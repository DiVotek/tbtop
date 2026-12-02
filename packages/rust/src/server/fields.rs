//! Field endpoints: async options (`select-options`, `relation-search`, table filter
//! options), creatable mini-forms (`select-create`, `relation-create`), `daterange-ranges`,
//! `live-region` and the chart/stat `data` source.

use laravel::http::{IntoResponse, Json, Response};
use laravel::routing::Params;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::dsl::{FieldBuilder, attribute_entries_of, rule_entries_of};
use crate::error::AdminError;

use super::context::ResolvedPage;
use super::options;
use super::query::RawQuery;

#[derive(Deserialize)]
pub(crate) struct FieldRoute {
    #[serde(rename = "tbtopField")]
    field: String,
}

#[derive(Deserialize)]
pub(crate) struct FilterRoute {
    #[serde(rename = "tbtopTable")]
    table: String,
    #[serde(rename = "tbtopFilter")]
    filter: String,
}

#[derive(Deserialize)]
pub(crate) struct RegionRoute {
    #[serde(rename = "tbtopRegion")]
    region: String,
}

#[derive(Deserialize)]
pub(crate) struct DataRoute {
    #[serde(rename = "tbtopData")]
    source: String,
}

/// `{deps}` posted by `daterange-ranges` and `live-region`.
#[derive(Debug, Default, Deserialize)]
struct DepsRequest {
    #[serde(default)]
    deps: Map<String, Value>,
}

fn find_field(page: &ResolvedPage, name: &str) -> Result<FieldBuilder, AdminError> {
    page.registry
        .field(name)
        .cloned()
        .ok_or_else(|| AdminError::not_found("Field not found."))
}

/// `POST …/select-options/{tbtopField}` and `POST …/relation-search/{tbtopField}`.
pub(crate) async fn options(
    Params(route): Params<FieldRoute>,
    page: ResolvedPage,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let field = find_field(&page, &route.field)?;
    let request = serde_json::from_value(Value::Object(body))?;
    Ok(Json(options::answer(&field, request, &page.ctx().locale).await?).into_response())
}

/// `POST …/tables/{tbtopTable}/filters/{tbtopFilter}/options`.
pub(crate) async fn filter_options(
    Params(route): Params<FilterRoute>,
    page: ResolvedPage,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let field = page
        .registry
        .table(&route.table)
        .and_then(|t| t.filters.iter().find(|f| f.name() == route.filter).cloned())
        .or_else(|| page.registry.field(&route.filter).cloned())
        .ok_or_else(|| AdminError::not_found("Filter field not found."))?;
    let request = serde_json::from_value(Value::Object(body))?;
    Ok(Json(options::answer(&field, request, &page.ctx().locale).await?).into_response())
}

/// `POST …/select-create/{tbtopField}` and `POST …/relation-create/{tbtopField}`.
pub(crate) async fn create(
    Params(route): Params<FieldRoute>,
    page: ResolvedPage,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let field = find_field(&page, &route.field)?;
    let locales = page.admin().content_locales();
    let rules = rule_entries_of(field.create_fields.iter(), &locales);
    let labels = attribute_entries_of(field.create_fields.iter(), &locales);
    let validator = page.admin().validator().attributes(labels);
    let validated = validator.validate(&body, &rules).await?;
    let deps = match body.get("deps") {
        Some(Value::Object(deps)) => deps.clone(),
        _ => Map::new(),
    };
    let handler = field
        .create_handler
        .ok_or_else(|| AdminError::bad_request("Field is not creatable."))?;
    Ok(Json(handler((validated, deps)).await?).into_response())
}

/// `POST …/daterange-ranges/{tbtopField}` — re-runs `disabled_ranges()` with `{deps}`.
pub(crate) async fn daterange_ranges(
    Params(route): Params<FieldRoute>,
    page: ResolvedPage,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let field = find_field(&page, &route.field)?;
    let DepsRequest { deps } = serde_json::from_value(Value::Object(body))?;
    let ranges: Vec<Value> = field
        .disabled_ranges_fn
        .map(|f| f(&deps).into_iter().map(|r| r.to_value()).collect())
        .unwrap_or_default();
    Ok(Json(json!({ "ranges": ranges })).into_response())
}

/// `POST …/live-region/{tbtopRegion}` — re-renders the region with `{deps}`.
pub(crate) async fn live_region(
    Params(route): Params<RegionRoute>,
    page: ResolvedPage,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let region = page
        .registry
        .live_region(&route.region)
        .ok_or_else(|| AdminError::not_found("Live region not found."))?;
    let DepsRequest { deps } = serde_json::from_value(Value::Object(body))?;
    let nodes = region.render_for(deps).await?;
    Ok(Json(json!({ "nodes": nodes })).into_response())
}

/// `GET …/data/{tbtopData}` — a chart's `query()` or a stat's value, with the query string.
pub(crate) async fn data(
    Params(route): Params<DataRoute>,
    RawQuery(params): RawQuery,
    page: ResolvedPage,
) -> Result<Response, AdminError> {
    let query = if let Some(chart) = page.registry.chart(&route.source) {
        chart.query_fn.clone()
    } else if let Some(stat) = page.registry.stat(&route.source) {
        stat.value_fn.clone()
    } else {
        return Err(AdminError::not_found("Data source not found."));
    };
    let data = match query {
        Some(f) => f(params).await?,
        None => Value::Null,
    };
    Ok(Json(json!({ "data": data })).into_response())
}
