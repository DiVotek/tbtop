//! `GET …/tables/{tbtopTable}/export/{tbtopAction}` — CSV or XLSX of the table's query.

use laravel::http::{HeaderValue, IntoResponse, Response, StatusCode, header};
use laravel::routing::Params;
use serde::Deserialize;
use serde_json::Value;

use crate::dsl::table::Row;
use crate::dsl::{Column, IntoNode, TableBuilder};
use crate::error::AdminError;
use crate::server::context::ResolvedPage;
use crate::server::export::{self, Cell, ExportFormat};
use crate::server::query::QueryParams;
use crate::server::respond;

use super::params::TableParams;
use super::projection::{Projection, field};
use super::{content_locale, driver, find_table, source};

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
    let params = find_export(&table, &route.action)?;
    let requested = query.format.as_deref().unwrap_or("csv");
    let Some(format) = offered_format(&params, requested) else {
        return Ok(respond::message(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("Export format \"{requested}\" is not offered."),
        ));
    };

    let driver = driver(&page, &table)?;
    let key = driver.key_for(source(&table));
    let mut tq = query.table.to_query(&table)?;
    if !query.ids.is_empty() {
        tq.clauses.push(crate::server::driver::Clause::In {
            field: key.to_string(),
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
    tq.select = Some(table.selected_fields(key));
    let res = driver.query(source(&table), &tq).await?;
    let Some(columns) = export_columns(&table, &query.columns) else {
        return Ok(respond::message(
            StatusCode::UNPROCESSABLE_ENTITY,
            "None of the requested columns can be exported.",
        ));
    };
    let locale = content_locale(&page);
    let projection = Projection {
        table: &table,
        key,
        locale: &locale,
    };
    let bytes = encode(format, &columns, &projection, &res.rows)?;
    let stem = params
        .filename
        .unwrap_or_else(|| format!("{}-{}", route.table, chrono::Utc::now().format("%Y-%m-%d")));
    attachment(format, &format!("{stem}.{}", format.extension()), bytes)
}

/// The export params of the table's header or bulk action called `action`.
fn find_export(table: &TableBuilder, action: &str) -> Result<ExportParams, AdminError> {
    table
        .header_actions
        .iter()
        .chain(&table.bulk_actions)
        .filter(|a| a.name == action)
        .find_map(|a| export_params(&a.clone().into_node().to_value()))
        .ok_or_else(|| AdminError::not_found("Export action not found."))
}

/// The `requested` format, when the action offers it.
fn offered_format(params: &ExportParams, requested: &str) -> Option<ExportFormat> {
    ExportFormat::parse(requested).filter(|f| {
        params
            .formats
            .iter()
            .any(|offered| offered.eq_ignore_ascii_case(f.extension()))
    })
}

/// The rows' picked columns as a CSV or XLSX file: each cell the value the table shows
/// (PHP `ExportColumns::cells`), or the column's `export_using` value.
fn encode(
    format: ExportFormat,
    columns: &[&Column],
    projection: &Projection<'_>,
    rows: &[Row],
) -> Result<Vec<u8>, AdminError> {
    let headers: Vec<String> = columns.iter().map(|c| export_header(c)).collect();
    let cells: Vec<Vec<Cell>> = rows
        .iter()
        .map(|row| {
            let projected = projection.row(row);
            columns
                .iter()
                .map(|col| {
                    let value = match col.export_fn {
                        Some(ref export) => export(field(row, &col.name), row),
                        None => projected.get(&col.name).cloned().unwrap_or(Value::Null),
                    };
                    export_cell(col, &value)
                })
                .collect()
        })
        .collect();
    match format {
        ExportFormat::Xlsx => export::encode_xlsx(&headers, &cells).map_err(AdminError::internal),
        _ => export::encode_csv(&headers, &cells).map_err(AdminError::internal),
    }
}

/// PHP `ExportCell::value`: what a file cell holds for a shown value. A boolean column says
/// Yes / No, a badge or select column its label, a list its items joined by `, `.
fn export_cell(col: &Column, value: &Value) -> Cell {
    if value.is_null() {
        return Cell::Text(String::new());
    }
    if col.kind.as_deref() == Some("boolean") || value.is_boolean() {
        return Cell::from_value(&Value::Bool(truthy(value)));
    }
    if let Some(label) = export_label(col, value) {
        return Cell::Text(label);
    }
    match value {
        Value::Array(items) if items.iter().all(|v| !v.is_object() && !v.is_array()) => {
            let text: Vec<String> = items.iter().map(scalar_text).collect();
            Cell::Text(text.join(", "))
        }
        other => Cell::from_value(other),
    }
}

/// PHP `filter_var($text, FILTER_VALIDATE_BOOL)` for text, `(bool)` otherwise.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::String(s) => matches!(
            s.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "on" | "yes"
        ),
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::Null => false,
        _ => true,
    }
}

/// A badge's label, or an editable select's option label, for the stored value.
fn export_label(col: &Column, value: &Value) -> Option<String> {
    let key = match value {
        Value::String(s) => s.clone(),
        Value::Number(n) if n.is_i64() || n.is_u64() => n.to_string(),
        _ => return None,
    };
    if col.kind.as_deref() == Some("badge") {
        return col
            .kind_meta
            .get("badge")?
            .get("labels")?
            .get(&key)?
            .as_str()
            .map(String::from);
    }
    col.editable_options
        .iter()
        .flatten()
        .find(|o| o.get("value").map(scalar_text).as_deref() == Some(key.as_str()))
        .and_then(|o| o.get("label")?.as_str().map(String::from))
}

fn scalar_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(b) => if *b { "1" } else { "0" }.into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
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

/// PHP `ExportColumns::resolve`: the visible value columns (a group gives its children)
/// the request picks, in declared order; without a pick the enabled ones, or all when none
/// is enabled. `None` when a pick matches nothing (a `422`).
fn export_columns<'t>(table: &'t TableBuilder, picked: &[String]) -> Option<Vec<&'t Column>> {
    let candidates: Vec<&Column> = table.value_columns().collect();
    if picked.is_empty() {
        let enabled: Vec<&Column> = candidates
            .iter()
            .copied()
            .filter(|c| export_enabled(c))
            .collect();
        return Some(if enabled.is_empty() {
            candidates
        } else {
            enabled
        });
    }
    let chosen: Vec<&Column> = candidates
        .into_iter()
        .filter(|c| picked.iter().any(|p| p == &c.name))
        .collect();
    (!chosen.is_empty()).then_some(chosen)
}

fn export_enabled(col: &Column) -> bool {
    col.export_opts
        .as_ref()
        .and_then(|e| e.get("on"))
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// The file's header: `export(label)`, else the column label, else its name.
fn export_header(col: &Column) -> String {
    col.export_opts
        .as_ref()
        .and_then(|e| e.get("label"))
        .and_then(Value::as_str)
        .or(col.label.as_deref())
        .unwrap_or(&col.name)
        .to_string()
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
