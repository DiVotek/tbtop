//! A bulk action's selection resolved against the table it was made in (PHP `BulkSelection`).
//!
//! The client sends `payload.bulk = {table, all, query}` next to `payload.selection`. With
//! `all` the user picked every row matching the table's state, so `query` (the table's own
//! query string: tab, search, colSearch, filters) is replayed through [`TableParams`] and
//! the selection becomes every matching key. Only a table whose bulk actions hold the
//! action may widen it, the same rule the export endpoint keeps: any other action gets
//! the checked keys, never more.

use serde::Deserialize;
use serde_json::Value;

use crate::error::AdminError;
use crate::server::context::ResolvedPage;
use crate::server::query::parse;

use super::params::TableParams;
use super::{driver, source};

/// `payload.bulk` as the client sends it.
#[derive(Debug, Deserialize)]
pub(crate) struct Bulk {
    pub table: String,
    #[serde(default)]
    pub all: bool,
    /// `""` arrives as `null` (the request's empty-string conversion).
    #[serde(default)]
    pub query: Option<String>,
}

/// The keys the action runs on: `checked`, or every row the table's state matches when the
/// user picked them all from a table that offers `action` as a bulk action.
pub(crate) async fn selection(
    page: &ResolvedPage,
    action: &str,
    bulk: Option<&Bulk>,
    checked: Vec<Value>,
) -> Result<Vec<Value>, AdminError> {
    let Some(bulk) = bulk.filter(|b| b.all) else {
        return Ok(checked);
    };
    let Some(table) = page
        .registry
        .table(&bulk.table)
        .filter(|t| t.bulk_actions.iter().any(|a| a.name == action))
    else {
        return Ok(checked);
    };
    let params: TableParams = serde_json::from_value(parse(bulk.query.as_deref().unwrap_or("")))?;
    let driver = driver(page, table)?;
    let source = source(table);
    let key = driver.key_for(source);
    let mut tq = params.to_query(table)?;
    tq.page = 1;
    tq.per_page = driver.count(source, &tq).await?.max(1);
    tq.select = Some(vec![key.to_string()]);
    let rows = driver.query(source, &tq).await?.rows;
    Ok(rows
        .iter()
        .filter_map(|row| row.get(key).cloned())
        .collect())
}
