//! `GET …/tables/{tbtopTable}/export/{tbtopAction}` — CSV or XLSX of the table's query.

use laravel::http::{HeaderValue, IntoResponse, Response, StatusCode, header};
use laravel::routing::Params;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::dsl::{Column, IntoNode, TableBuilder};
use crate::error::AdminError;
use crate::server::context::ResolvedPage;
use crate::server::export::{self, Cell, ExportFormat};
use crate::server::query::QueryParams;
use crate::server::respond;

use super::params::TableParams;
use super::{find_table, source};

#[derive(Deserialize)]
pub(crate) struct ExportRoute {
    #[serde(rename = "tbtopTable")]
    table: String,
    #[serde(rename = "tbtopAction")]
    action: String,
}

/// The table's state plus the export dialog's pick.
#[derive(Debug, Deserialize)]
pub(crate) struct ExportQuery {
    #[serde(flatten)]
    table: TableParams,
    format: Option<String>,
    #[serde(default)]
    columns: Vec<String>,
    #[serde(default)]
    ids: Vec<String>,
}

/// The `tbtop.export` params of a serialized action node, when it is an export action.
struct ExportParams {
    formats: Vec<String>,
    max_rows: usize,
    filename: Option<String>,
}

pub(crate) async fn download(
    Params(route): Params<ExportRoute>,
    QueryParams(query): QueryParams<ExportQuery>,
    page: ResolvedPage,
) -> Result<Response, AdminError> {
    let table = find_table(&page, &route.table)?;
    let params = table
        .header_actions
        .iter()
        .chain(&table.bulk_actions)
        .filter(|a| a.name == route.action)
        .find_map(|a| export_params(&a.clone().into_node().to_value()))
        .ok_or_else(|| AdminError::not_found("Export action not found."))?;
    let requested = query.format.as_deref().unwrap_or("csv");
    let Some(format) = ExportFormat::parse(requested).filter(|f| {
        params
            .formats
            .iter()
            .any(|offered| offered.eq_ignore_ascii_case(f.extension()))
    }) else {
        return Ok(respond::message(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("Export format \"{requested}\" is not offered."),
        ));
    };

    let driver = page.admin().query_driver()?;
    let mut tq = query.table.to_query(&table)?;
    if !query.ids.is_empty() {
        tq.clauses.push(crate::server::driver::Clause::In {
            field: driver.key_name_for(source(&table)).to_string(),
            values: query.ids.iter().cloned().map(Value::String).collect(),
        });
    }
    let total = driver.count(source(&table), &tq).await?;
    if total > params.max_rows {
        return Ok(respond::message(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!(
                "The export is limited to {} rows; narrow the table first.",
                params.max_rows
            ),
        ));
    }
    tq.page = 1;
    tq.per_page = total.max(1);
    let res = driver.query(source(&table), &tq).await?;
    let bytes = encode(format, &export_columns(&table, &query.columns), &res.rows)?;
    let stem = params
        .filename
        .unwrap_or_else(|| format!("{}-{}", route.table, chrono::Utc::now().format("%Y-%m-%d")));
    attachment(format, &format!("{stem}.{}", format.extension()), bytes)
}

/// The rows' picked columns as a CSV or XLSX file.
fn encode(
    format: ExportFormat,
    columns: &[(&str, String)],
    rows: &[Map<String, Value>],
) -> Result<Vec<u8>, AdminError> {
    let headers: Vec<String> = columns.iter().map(|(_, h)| h.clone()).collect();
    let cells: Vec<Vec<Cell>> = rows
        .iter()
        .map(|row| {
            columns
                .iter()
                .map(|(k, _)| Cell::from_value(row.get(*k).unwrap_or(&Value::Null)))
                .collect()
        })
        .collect();
    match format {
        ExportFormat::Xlsx => export::encode_xlsx(&headers, &cells).map_err(AdminError::internal),
        _ => export::encode_csv(&headers, &cells).map_err(AdminError::internal),
    }
}

fn attachment(
    format: ExportFormat,
    filename: &str,
    bytes: Vec<u8>,
) -> Result<Response, AdminError> {
    let value = |v: &str| HeaderValue::from_str(v).map_err(AdminError::internal);
    let headers = [
        (header::CONTENT_TYPE, value(format.content_type())?),
        (
            header::CONTENT_DISPOSITION,
            value(&export::attachment(filename))?,
        ),
        (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
    ];
    Ok((headers, bytes).into_response())
}

/// The picked (else all) exportable columns, with their export headers.
fn export_columns<'t>(table: &'t TableBuilder, picked: &[String]) -> Vec<(&'t str, String)> {
    let exported = |c: &Column| {
        c.export_opts
            .as_ref()
            .and_then(|e| e.get("on"))
            .and_then(Value::as_bool)
            .unwrap_or(true)
    };
    table
        .columns
        .iter()
        .filter(|c| picked.is_empty() || picked.iter().any(|p| p == &c.name))
        .filter(|c| exported(c))
        .map(|c| {
            let header = c
                .export_opts
                .as_ref()
                .and_then(|e| e.get("label"))
                .and_then(Value::as_str)
                .or(c.label.as_deref())
                .unwrap_or(&c.name)
                .to_string();
            (c.name.as_str(), header)
        })
        .collect()
}

fn export_params(node: &Value) -> Option<ExportParams> {
    let spec = node.pointer("/options/spec")?;
    if spec.get("handler").and_then(Value::as_str) != Some("tbtop.export") {
        return None;
    }
    let params = spec.get("params")?;
    Some(ExportParams {
        formats: params
            .get("formats")
            .and_then(Value::as_array)
            .map(|f| {
                f.iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_else(|| vec!["csv".into()]),
        max_rows: params
            .get("maxRows")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(50_000),
        filename: params
            .get("filename")
            .and_then(Value::as_str)
            .filter(|f| !f.is_empty())
            .map(String::from),
    })
}
