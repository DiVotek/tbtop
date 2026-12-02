//! Field endpoints: async options (`select-options`, `relation-search`, table filter
//! options), creatable mini-forms (`select-create`, `relation-create`), `daterange-ranges`,
//! `live-region` and the chart/stat `data` source.

use laravel::http::{IntoResponse, Json, Response};
use laravel::routing::Params;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::dsl::{FieldBuilder, FieldOption, rule_entries_of};
use crate::error::AdminError;

use super::context::ResolvedPage;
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

/// The options protocol: `{search}` searches, `{value}` resolves one saved value,
/// `{values}` resolves many; `deps` carries the `dependsOn()` values.
#[derive(Debug, Default, Deserialize)]
struct OptionsRequest {
    #[serde(default)]
    search: Option<String>,
    #[serde(default)]
    value: Option<Value>,
    #[serde(default)]
    values: Option<Vec<Value>>,
    #[serde(default)]
    deps: Map<String, Value>,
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
    answer_options(&field, serde_json::from_value(Value::Object(body))?).await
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
    answer_options(&field, serde_json::from_value(Value::Object(body))?).await
}

async fn answer_options(field: &FieldBuilder, req: OptionsRequest) -> Result<Response, AdminError> {
    let wire = |options: Vec<FieldOption>| -> Vec<Value> {
        options.into_iter().map(|o| o.to_value()).collect()
    };
    if let Some(value) = req.value {
        let option = hydrate(field, vec![value], &req.deps)
            .await?
            .into_iter()
            .next();
        return Ok(Json(json!({ "option": option.map(|o| o.to_value()) })).into_response());
    }
    if let Some(values) = req.values {
        let options = hydrate(field, values, &req.deps).await?;
        return Ok(Json(json!({ "options": wire(options) })).into_response());
    }
    let options = match field.options_query {
        Some(ref query) => query((req.search.unwrap_or_default(), req.deps)).await?,
        None => Vec::new(),
    };
    Ok(Json(json!({ "options": wire(options) })).into_response())
}

/// Saved values to options: the field's `on_load`, else its query filtered to the values.
async fn hydrate(
    field: &FieldBuilder,
    values: Vec<Value>,
    deps: &Map<String, Value>,
) -> Result<Vec<FieldOption>, AdminError> {
    if let Some(ref load) = field.options_load {
        return load((values, deps.clone())).await;
    }
    let Some(ref query) = field.options_query else {
        return Ok(Vec::new());
    };
    let needles: Vec<String> = values
        .iter()
        .map(|v| match v {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        })
        .collect();
    let all = query((String::new(), deps.clone())).await?;
    Ok(all
        .into_iter()
        .filter(|o| needles.contains(&o.value))
        .collect())
}

/// `POST …/select-create/{tbtopField}` and `POST …/relation-create/{tbtopField}`.
pub(crate) async fn create(
    Params(route): Params<FieldRoute>,
    page: ResolvedPage,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let field = find_field(&page, &route.field)?;
    let rules = rule_entries_of(field.create_fields.iter());
    let validated = page.admin().validator().validate(&body, &rules).await?;
    let handler = field
        .create_handler
        .ok_or_else(|| AdminError::bad_request("Field is not creatable."))?;
    Ok(Json(handler(validated).await?).into_response())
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
    Ok(Json(json!({ "nodes": region.render_nodes(&deps) })).into_response())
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
