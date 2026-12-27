//! `POST …/cells/{tbtopTable}/{tbtopColumn}` (inline edit) and
//! `POST …/tables/{tbtopTable}/reorder`.

use laravel::http::{IntoResponse, Json, Response, StatusCode};
use laravel::routing::Params;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::dsl::rule_walker::{option_values, with_numeric_rule, with_options_rule};
use crate::dsl::{Column, Effects, InlineSaveCtx, Rule, TableBuilder};
use crate::error::AdminError;
use crate::server::context::ResolvedPage;
use crate::server::respond;

use super::{TableRoute, driver, find_table, source};

#[derive(Deserialize)]
pub(crate) struct CellRoute {
    #[serde(rename = "tbtopTable")]
    table: String,
    #[serde(rename = "tbtopColumn")]
    column: String,
}

/// An inline edit: the row key and the new value, bare or wrapped in `{payload}`.
#[derive(Deserialize)]
struct CellEdit {
    id: Value,
    #[serde(default)]
    value: Value,
}

pub(crate) async fn update(
    Params(route): Params<CellRoute>,
    page: ResolvedPage,
    Json(mut body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let table = find_table(&page, &route.table)?;
    let edit = match body.remove("payload") {
        Some(Value::Object(payload)) => payload,
        _ => body,
    };
    if !edit.contains_key("id") {
        return Ok(respond::message(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Missing row id.",
        ));
    }
    let CellEdit { id, mut value } = serde_json::from_value(Value::Object(edit))?;
    // A column gated out by `hidden()` / `visible(false)` is never editable.
    let col = table
        .visible_columns()
        .find(|c| c.name == route.column)
        .ok_or_else(|| AdminError::not_found("Column not found."))?;
    if col.editable_as.is_none() {
        return Err(AdminError::forbidden("Column is not editable."));
    }
    let cell_rules = cell_rules(col);
    if !cell_rules.is_empty() {
        value = validate_cell(&page, &table, col, cell_rules, value).await?;
    }

    if let Some(check) = col.on_save_check {
        check(&col.name, &value)?;
    }
    let patch: Map<String, Value> = [(col.name.clone(), value.clone())].into_iter().collect();
    let driver = driver(&page, &table)?;
    driver.update_row(source(&table), &id, &patch).await?;

    // Like PHP's RespondsWithEffects: a save that returns no effects refreshes the table,
    // so recomputed cells, summaries and tab counts come back from the server.
    let custom = match col.on_save_fn {
        Some(ref on_save) => {
            on_save(InlineSaveCtx {
                id,
                column: col.name.clone(),
                value,
                user: page.ctx().user.clone(),
            })
            .await?
        }
        None => None,
    };
    let effects = custom
        .unwrap_or_else(|| Effects::new().refresh_table(&table.name))
        .to_value();
    Ok(Json(json!({ "effects": effects })).into_response())
}

/// The column's edit rules, plus the `in` / `numeric` rule its editor kind implies.
fn cell_rules(col: &Column) -> Vec<Rule> {
    match (&col.editable_as, &col.editable_options) {
        (Some(kind), Some(options)) if kind == "select" => {
            with_options_rule(Some(option_values(options)), col.editable_rules.clone())
        }
        (Some(kind), _) if kind == "number" => with_numeric_rule(col.editable_rules.clone()),
        _ => col.editable_rules.clone(),
    }
}

/// The edited value once `rules` pass, as the validator returns it.
async fn validate_cell(
    page: &ResolvedPage,
    table: &TableBuilder,
    col: &Column,
    cell_rules: Vec<Rule>,
    value: Value,
) -> Result<Value, AdminError> {
    let data: Map<String, Value> = [(col.name.clone(), value)].into_iter().collect();
    let rules = [(col.name.clone(), cell_rules)];
    // `unique` / `exists` on an inline edit ask the table's own driver.
    let mut validator = page.admin().validator().driver(driver(page, table)?);
    if let Some(label) = &col.label {
        validator = validator.attribute(col.name.clone(), label.clone());
    }
    let validated = validator.validate(&data, &rules).await?;
    Ok(validated.get(&col.name).cloned().unwrap_or(Value::Null))
}

#[derive(Deserialize)]
struct ReorderBody {
    #[serde(default)]
    ids: Vec<Value>,
    /// Rows on the pages before this one, `(page - 1) * per_page`; absent is 0.
    #[serde(default)]
    offset: u64,
}

pub(crate) async fn reorder(
    Params(route): Params<TableRoute>,
    page: ResolvedPage,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let table = find_table(&page, &route.table)?;
    let Some(column) = table.reorder_column.clone() else {
        return Ok(respond::message(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Table is not reorderable.",
        ));
    };
    let ReorderBody { ids, offset } = serde_json::from_value(Value::Object(body))?;
    let driver = driver(&page, &table)?;
    driver
        .reorder(source(&table), &column, &ids, offset)
        .await?;
    let effects = Effects::new().refresh_table(&table.name).to_value();
    Ok(Json(json!({ "effects": effects })).into_response())
}
