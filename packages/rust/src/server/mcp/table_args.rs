//! `query()`'s arguments: a table read checked against what `search()` listed, turned into
//! the query string the browser would send; or a field's or filter's options lookup.

use serde_json::{Map, Value, json};

use crate::dsl::{FieldBuilder, TableBuilder};
use crate::server::options;
use crate::server::query::parse;
use crate::server::tables::params::TableParams;

use super::surface::{Surface, describe_table, is_served};
use super::tools::{scalar_text, text_of};
use super::{ToolResult, agent_err};

const ROW_ARGS: [&str; 7] = [
    "pageNumber",
    "perPage",
    "columnSearch",
    "filters",
    "tab",
    "sort",
    "dir",
];

fn is_sent(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Object(m)) => !m.is_empty(),
        Some(_) => true,
    }
}

fn is_text(value: &Value) -> bool {
    matches!(value, Value::String(_) | Value::Number(_))
}

fn strings(described: &Map<String, Value>, key: &str) -> Vec<String> {
    described
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(String::from)
        .collect()
}

/// The table read `args` asks for, refusing a sort, dir, perPage, filter, columnSearch or
/// search the description does not list. A lone `dir` sorts by the default field.
pub(crate) fn table_params(
    _surface: &Surface<'_>,
    table: &TableBuilder,
    args: &Map<String, Value>,
) -> ToolResult<TableParams> {
    let described = describe_table(table);
    let (sort, dir) = sort_and_dir(table, &described, args)?;
    check_per_page(table, args.get("perPage"))?;
    let filters = object_arg(args, "filters");
    check_filters(table, &filters)?;
    let column_search = object_arg(args, "columnSearch");
    check_column_search(&table.name, &described, &column_search)?;
    check_search(&table.name, &described, args)?;
    let query = browser_query(args, sort, dir, &column_search, &filters);
    let tree = parse(&query);
    serde_json::from_value(tree).map_err(|err| agent_err!("Invalid table arguments: {err}"))
}

/// The sent value of `key`, when it is not null or empty.
fn sent<'a>(args: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    args.get(key).filter(|v| is_sent(Some(v)))
}

/// The object `key` holds, or an empty one.
fn object_arg(args: &Map<String, Value>, key: &str) -> Map<String, Value> {
    match args.get(key) {
        Some(Value::Object(map)) => map.clone(),
        _ => Map::new(),
    }
}

/// The checked sort and dir; a lone `dir` takes the table's default sort field.
fn sort_and_dir<'a>(
    table: &TableBuilder,
    described: &Map<String, Value>,
    args: &'a Map<String, Value>,
) -> ToolResult<(Option<String>, Option<&'a Value>)> {
    let name = &table.name;
    let mut sort = sent(args, "sort").map(text_of);
    if let Some(ref wanted) = sort
        && !strings(described, "sortable").contains(wanted)
    {
        return Err(agent_err!(
            "Unknown sort \"{wanted}\" for table \"{name}\"."
        ));
    }
    let dir = sent(args, "dir");
    if let Some(dir) = dir
        && dir != "asc"
        && dir != "desc"
    {
        return Err(agent_err!("dir must be \"asc\" or \"desc\"."));
    }
    if sort.is_none() && dir.is_some() {
        let (field, _) = table
            .default_sort_spec()
            .ok_or_else(|| agent_err!("dir needs sort for table \"{name}\"."))?;
        sort = Some(field);
    }
    Ok((sort, dir))
}

fn check_filters(table: &TableBuilder, filters: &Map<String, Value>) -> ToolResult<()> {
    let name = &table.name;
    for key in filters.keys() {
        if !table.filters.iter().any(|f| f.name() == key) {
            return Err(agent_err!("Unknown filter \"{key}\" for table \"{name}\"."));
        }
    }
    Ok(())
}

fn check_column_search(
    name: &str,
    described: &Map<String, Value>,
    column_search: &Map<String, Value>,
) -> ToolResult<()> {
    let searchable = strings(described, "columnSearch");
    for (key, value) in column_search {
        if !searchable.contains(key) {
            return Err(agent_err!(
                "Column \"{key}\" is not searchable in table \"{name}\"."
            ));
        }
        if !value.is_null() && !is_text(value) {
            return Err(agent_err!(
                "columnSearch \"{key}\" must be text for table \"{name}\"."
            ));
        }
    }
    Ok(())
}

fn check_search(
    name: &str,
    described: &Map<String, Value>,
    args: &Map<String, Value>,
) -> ToolResult<()> {
    if !is_sent(args.get("search")) {
        return Ok(());
    }
    if !described.contains_key("search") {
        return Err(agent_err!("Table \"{name}\" has no search."));
    }
    if !args.get("search").is_some_and(is_text) {
        return Err(agent_err!("search must be text for table \"{name}\"."));
    }
    Ok(())
}

/// The query string the browser's table sends for these (checked) arguments.
fn browser_query(
    args: &Map<String, Value>,
    sort: Option<String>,
    dir: Option<&Value>,
    column_search: &Map<String, Value>,
    filters: &Map<String, Value>,
) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    let scalar = |key: &str| sent(args, key).map(text_of);
    if let Some(page) = scalar("pageNumber") {
        query.append_pair("page", &page);
    }
    if let Some(per_page) = scalar("perPage") {
        query.append_pair("perPage", &per_page);
    }
    if let Some(sort) = sort {
        query.append_pair("sort", &sort);
    }
    if let Some(dir) = dir {
        query.append_pair("dir", &text_of(dir));
    }
    for key in ["search", "tab"] {
        if let Some(value) = scalar(key) {
            query.append_pair(key, &value);
        }
    }
    for (key, value) in column_search {
        if !value.is_null() {
            query.append_pair(&format!("colSearch[{key}]"), &text_of(value));
        }
    }
    for (key, value) in filters {
        match value {
            Value::Null => {}
            Value::Array(items) => {
                for item in items {
                    query.append_pair(&format!("filters[{key}][]"), &text_of(item));
                }
            }
            Value::Object(bounds) => {
                for (bound, v) in bounds {
                    query.append_pair(&format!("filters[{key}][{bound}]"), &text_of(v));
                }
            }
            scalar => {
                query.append_pair(&format!("filters[{key}]"), &text_of(scalar));
            }
        }
    }
    query.finish()
}

fn check_per_page(table: &TableBuilder, per_page: Option<&Value>) -> ToolResult<()> {
    if !is_sent(per_page) {
        return Ok(());
    }
    let mut allowed: Vec<u64> = std::iter::once(table.default_per_page())
        .chain(table.per_page_options().iter().copied())
        .collect();
    allowed.sort_unstable();
    allowed.dedup();
    if per_page
        .and_then(Value::as_u64)
        .is_some_and(|n| allowed.contains(&n))
    {
        return Ok(());
    }
    let list: Vec<String> = allowed.iter().map(u64::to_string).collect();
    Err(agent_err!(
        "perPage {} is not one of {}.",
        per_page.map(text_of).unwrap_or_default(),
        list.join(", ")
    ))
}

/// `query()`'s options lookup; `None` when the call reads rows.
pub(crate) async fn options_lookup(
    surface: &Surface<'_>,
    args: &Map<String, Value>,
) -> ToolResult<Option<Value>> {
    let given = |key: &str| args.get(key).is_some_and(|v| !v.is_null());
    if given("table") && (given("executable") || given("field")) {
        return Err(agent_err!(
            "Pass either table (with filter for options) or executable with field, not both."
        ));
    }
    if given("executable") != given("field") || (given("filter") && !given("table")) {
        return Err(agent_err!(
            "field and executable go together; filter needs table."
        ));
    }
    if !given("table") && !given("executable") {
        return Err(agent_err!("Pass table, or executable with field."));
    }
    if !given("executable") && !given("filter") {
        if given("deps") {
            return Err(agent_err!(
                "deps applies only to an options lookup (executable + field, or table + filter)."
            ));
        }
        return Ok(None);
    }
    if ROW_ARGS.iter().any(|arg| given(arg)) {
        return Err(agent_err!(
            "Row arguments do not apply to an options lookup."
        ));
    }
    let search = args.get("search").and_then(scalar_text).unwrap_or_default();
    let deps = match args.get("deps") {
        Some(Value::Object(d)) => d.clone(),
        _ => Map::new(),
    };
    if given("executable") {
        let executable = args.get("executable").map(text_of).unwrap_or_default();
        let name = args.get("field").map(text_of).unwrap_or_default();
        let field = lookup_field(surface, &executable, &name)?;
        return serve(surface, &field, &format!("Field \"{name}\""), search, deps)
            .await
            .map(Some);
    }
    let table_name = args.get("table").map(text_of).unwrap_or_default();
    let table = surface
        .page
        .registry
        .table(&table_name)
        .ok_or_else(|| agent_err!("Table \"{table_name}\" is not on this page."))?;
    let name = args.get("filter").map(text_of).unwrap_or_default();
    let field = table
        .filters
        .iter()
        .find(|f| f.name() == name)
        .ok_or_else(|| agent_err!("Unknown filter \"{name}\" for table \"{table_name}\"."))?;
    serve(surface, field, &format!("Filter \"{name}\""), search, deps)
        .await
        .map(Some)
}

/// A field inside the named executable's form, so `mcp(false)` and the gates hold.
fn lookup_field(surface: &Surface<'_>, executable: &str, name: &str) -> ToolResult<FieldBuilder> {
    let (page, action) = executable.split_once(':').unwrap_or((executable, ""));
    let here = super::tools::page_id(surface.page.page.as_ref());
    if page != here {
        return Err(agent_err!(
            "Executable \"{executable}\" is not on page \"{here}\"."
        ));
    }
    let (_, form) = surface.executable(action)?;
    if let Some(form) = form {
        let (fields, _) = surface.form_shape(&form);
        if let Some((_, field)) = fields.into_iter().find(|(key, _)| key == name) {
            return Ok(field);
        }
    }
    Err(agent_err!(
        "Field \"{name}\" is not in the form of \"{executable}\"."
    ))
}

async fn serve(
    surface: &Surface<'_>,
    field: &FieldBuilder,
    what: &str,
    search: String,
    deps: Map<String, Value>,
) -> ToolResult {
    if !is_served(field) {
        return Err(agent_err!(
            "{what} has no dynamic options; search() lists its options."
        ));
    }
    let wire = field.clone();
    let options = crate::dsl::IntoNode::into_node(wire).options;
    for parent in options
        .get("dependsOn")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if !deps
            .get(parent)
            .and_then(scalar_text)
            .is_some_and(|v| !v.is_empty())
        {
            return Err(agent_err!("{what} needs deps.{parent} (dependsOn)."));
        }
    }
    let request = serde_json::from_value(json!({ "search": search, "deps": deps }))?;
    let answer = options::answer(field, request, &surface.page.ctx().locale).await?;
    let list: Vec<Value> = answer["options"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|o| json!({ "value": o["value"], "label": o["label"] }))
        .collect();
    Ok(json!({ "options": list }))
}
