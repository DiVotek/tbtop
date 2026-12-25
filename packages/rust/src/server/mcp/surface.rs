//! What a built page offers an agent: its executables (server actions and submit forms)
//! with their fields and rules, its tables, and what was left out and why. Also the tools'
//! descriptions and schemas, as the PHP server (`SearchTool`/`QueryTool`/`ExecuteTool`)
//! lists them.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Map, Value, json};

use crate::dsl::{ActionBuilder, FieldBuilder, FormBuilder, IntoNode, TableBuilder};
use crate::server::context::ResolvedPage;

use super::files::{data_get, is_remote, sent_at};
use super::richtext;
use super::tools::{Call, page_id};
use super::{ToolResult, agent_err};

const FILE_KINDS: [&str; 2] = ["upload", "media"];

/// Rules by field key, as Laravel rule strings.
pub(crate) type Rules = BTreeMap<String, Vec<String>>;

/// A form's fields by rule key (a repeater's row fields as `name.*.child`), in document order.
pub(crate) type Fields = Vec<(String, FieldBuilder)>;

/// One page as the agent sees it.
pub(crate) struct Surface<'a> {
    pub call: &'a Call<'a>,
    pub page: &'a ResolvedPage,
    /// The page's wire tree, walked for where each action sits.
    wire: Value,
}

/// Where an action sits: the form it submits (when it needs one) and its table.
#[derive(Default, Clone)]
struct Placement {
    form: Option<String>,
    table: Option<String>,
}

/// Whether a field of `kind` stays out of MCP: a file field, unless the server fetches URLs
/// and it is an upload.
pub(crate) fn excludes_kind(kind: &str, files: bool) -> bool {
    FILE_KINDS.contains(&kind) && !(files && kind == "upload")
}

impl<'a> Surface<'a> {
    pub fn of(call: &'a Call<'a>, page: &'a ResolvedPage) -> Self {
        Self {
            call,
            page,
            wire: page.structure.to_value(),
        }
    }

    fn id(&self, name: &str) -> String {
        format!("{}:{name}", page_id(self.page.page.as_ref()))
    }

    /// `search(page)`'s answer: executables, tables, excluded.
    pub fn describe(&self, with_values: bool) -> ToolResult<Map<String, Value>> {
        let mut executables = Vec::new();
        let mut excluded = Vec::new();
        let placements = self.placements();
        let mut names: Vec<&ActionBuilder> = self.page.registry.actions().collect();
        names.sort_by(|a, b| a.name.cmp(&b.name));
        for action in names {
            let id = self.id(&action.name);
            let Some(action) = self.exposed_action(&action.name) else {
                continue;
            };
            if action.is_custom() {
                excluded.push(json!({ "id": id, "reason": "client-only custom action: it runs in the browser" }));
                continue;
            }
            if action.handler.is_none() {
                continue;
            }
            let form = self.enclosing_form(&action.name);
            if let Some(reason) = self.unfillable_reason(form.as_ref(), !action.skip_validation) {
                excluded.push(json!({ "id": id, "reason": reason }));
                continue;
            }
            let table = placements.get(&action.name).and_then(|p| p.table.clone());
            executables.push(self.describe_action(&id, &action, form.as_ref(), table, with_values));
        }
        let mut forms: Vec<&FormBuilder> = self.page.registry.forms().collect();
        forms.sort_by(|a, b| a.name.cmp(&b.name));
        for form in forms {
            if form.submit_handler.is_none() || self.page.registry.action(&form.name).is_some() {
                continue;
            }
            let id = self.id(&form.name);
            if let Some(reason) = self.unfillable_reason(Some(form), true) {
                excluded.push(json!({ "id": id, "reason": reason }));
                continue;
            }
            let mut entry = Map::new();
            entry.insert("id".into(), json!(id));
            entry.insert("kind".into(), json!("form"));
            entry.extend(self.describe_form(form, with_values));
            executables.push(Value::Object(entry));
        }
        if find_kind(&self.wire, "mediaLibrary") {
            excluded.push(json!({ "id": self.id("mediaLibrary"), "reason": "client-only media library: it runs in the browser" }));
        }
        let mut tables: Vec<&TableBuilder> = self.page.registry.tables().collect();
        tables.sort_by(|a, b| a.name.cmp(&b.name));
        let mut described = Vec::new();
        for table in tables {
            described.push(Value::Object(describe_table(table)));
            if table.reorder_column.is_some() {
                excluded.push(json!({ "id": self.id(&format!("{}.reorder", table.name)), "reason": "drag-reorder runs in the browser" }));
            }
        }
        let mut out = Map::new();
        out.insert("executables".into(), Value::Array(executables));
        out.insert("tables".into(), Value::Array(described));
        out.insert("excluded".into(), Value::Array(excluded));
        Ok(out)
    }

    /// [`describe`](Self::describe) cut to an index for the bare `search()`.
    pub fn brief(&self) -> ToolResult<Map<String, Value>> {
        let mut full = self.describe(false)?;
        let executables: Vec<Value> = full["executables"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| {
                let mut brief = Map::new();
                for key in ["id", "kind", "label"] {
                    if let Some(v) = e.get(key) {
                        brief.insert(key.into(), v.clone());
                    }
                }
                Value::Object(brief)
            })
            .collect();
        let tables: Vec<Value> = full["tables"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| t["table"].clone())
            .collect();
        let mut out = Map::new();
        out.insert("executables".into(), Value::Array(executables));
        out.insert("tables".into(), Value::Array(tables));
        out.insert(
            "excluded".into(),
            full.remove("excluded").unwrap_or(json!([])),
        );
        Ok(out)
    }

    /// The action `name` when an agent may run it: MCP on and its gate passed.
    fn exposed_action(&self, name: &str) -> Option<ActionBuilder> {
        let action = self.page.registry.action(name)?;
        if !action.mcp_enabled {
            return None;
        }
        if let Some((ability, args)) = &action.ability
            && !self.page.ctx().allows(ability, args)
        {
            return None;
        }
        Some(action.clone())
    }

    /// What `execute()` runs for `name`: its action (`None` for a submit form) and the form
    /// it submits; anything `search()` does not list is refused.
    pub fn executable(
        &self,
        name: &str,
    ) -> ToolResult<(Option<ActionBuilder>, Option<FormBuilder>)> {
        let id = self.id(name);
        let refused =
            || agent_err!("\"{id}\" is not executable here. Call search() for this page.");
        if self.page.registry.action(name).is_some() {
            let action = self.exposed_action(name).ok_or_else(refused)?;
            if action.handler.is_none() || action.is_custom() {
                return Err(refused());
            }
            let form = self.enclosing_form(name);
            if self
                .unfillable_reason(form.as_ref(), !action.skip_validation)
                .is_some()
            {
                return Err(refused());
            }
            return Ok((Some(action), form));
        }
        if let Some(form) = self.page.registry.form(name)
            && form.submit_handler.is_some()
        {
            if self.unfillable_reason(Some(form), true).is_some() {
                return Err(refused());
            }
            return Ok((None, Some(form.clone())));
        }
        Err(agent_err!(
            "Unknown executable \"{id}\". Call search() for this page."
        ))
    }

    /// Where every action sits in the wire tree: the form around it (for an action that needs
    /// the form) and the table whose action lists hold it. The first placement wins.
    fn placements(&self) -> HashMap<String, Placement> {
        fn walk(value: &Value, outer: &Placement, out: &mut HashMap<String, Placement>) {
            match value {
                Value::Array(items) => items.iter().for_each(|v| walk(v, outer, out)),
                Value::Object(node) => {
                    let kind = node.get("kind").and_then(Value::as_str);
                    let name = node
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|n| !n.is_empty());
                    if kind == Some("action")
                        && let Some(name) = name
                    {
                        let needs_form = node
                            .get("options")
                            .and_then(|o| o.get("spec"))
                            .and_then(|s| s.get("needs"))
                            .and_then(Value::as_array)
                            .is_some_and(|needs| needs.iter().any(|n| n == "form"));
                        out.entry(name.to_string()).or_insert_with(|| Placement {
                            form: outer.form.clone().filter(|_| needs_form),
                            table: outer.table.clone(),
                        });
                    }
                    let mut inner = outer.clone();
                    match (kind, name) {
                        (Some("form"), Some(name)) => inner.form = Some(name.to_string()),
                        (Some("table"), Some(name)) => inner.table = Some(name.to_string()),
                        _ => {}
                    }
                    node.values().for_each(|v| walk(v, &inner, out));
                }
                _ => {}
            }
        }
        let mut out = HashMap::new();
        walk(&self.wire, &Placement::default(), &mut out);
        out
    }

    /// The form an action that needs `form` submits: the one around it.
    pub fn enclosing_form(&self, action: &str) -> Option<FormBuilder> {
        let name = self.placements().remove(action)?.form?;
        self.page.registry.form(&name).cloned()
    }

    /// The table whose bulk actions hold `action`, as the browser names it.
    pub fn bulk_table_of(&self, action: &str) -> Option<String> {
        let mut tables: Vec<&TableBuilder> = self.page.registry.tables().collect();
        tables.sort_by(|a, b| a.name.cmp(&b.name));
        tables
            .into_iter()
            .find(|t| t.bulk_actions.iter().any(|a| a.name == action))
            .map(|t| t.name.clone())
    }

    /// The form's fields by rule key, and its rules.
    pub fn form_shape(&self, form: &FormBuilder) -> (Fields, Rules) {
        let mut fields = Vec::new();
        for field in form.all_fields().into_iter().filter(|f| f.is_included()) {
            push_keyed(&mut fields, "", field);
        }
        let locales = self.page.admin().content_locales();
        let mut rules = Rules::new();
        for (key, list) in form.field_rule_entries(&locales) {
            rules
                .entry(key)
                .or_default()
                .extend(list.iter().map(crate::dsl::Rule::to_rule_string));
        }
        (fields, rules)
    }

    fn describe_action(
        &self,
        id: &str,
        action: &ActionBuilder,
        form: Option<&FormBuilder>,
        table: Option<String>,
        with_values: bool,
    ) -> Value {
        let options = action.clone().into_node().options;
        let mut entry = Map::new();
        entry.insert("id".into(), json!(id));
        entry.insert("kind".into(), json!("action"));
        if let Some(label) = options
            .get("label")
            .and_then(Value::as_str)
            .filter(|l| !l.is_empty())
        {
            entry.insert("label".into(), json!(label));
        }
        if let Some(title) = options
            .get("confirm")
            .and_then(|c| c.get("title"))
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
        {
            entry.insert("confirm".into(), json!(title));
        }
        let needs: Vec<&str> = action.needs().iter().map(|n| n.as_str()).collect();
        if !needs.is_empty() {
            entry.insert("needs".into(), json!(needs));
        }
        if let Some(table) = table {
            entry.insert("table".into(), json!(table));
        }
        if let Some(form) = form {
            entry.insert(
                "form".into(),
                Value::Object(self.describe_form(form, with_values)),
            );
        }
        Value::Object(entry)
    }

    fn describe_form(&self, form: &FormBuilder, with_values: bool) -> Map<String, Value> {
        let (fields, rules) = self.form_shape(form);
        let shape = describe_fields(&fields, &rules, self.call.files());
        let mut out = Map::new();
        out.insert("form".into(), json!(form.name));
        if !shape.excluded.is_empty() {
            out.insert(
                "excludedFields".into(),
                Value::Array(shape.excluded.clone()),
            );
        }
        if with_values {
            let shown: Vec<&str> = shape
                .described
                .iter()
                .filter(|f| f["kind"] != "password")
                .filter_map(|f| f["name"].as_str())
                .collect();
            let values: Map<String, Value> = form
                .seeded_record()
                .into_iter()
                .filter(|(k, _)| shown.contains(&k.as_str()))
                .collect();
            if !values.is_empty() {
                out.insert("values".into(), Value::Object(values));
            }
        }
        out.insert("fields".into(), Value::Array(shape.described));
        out
    }

    /// Why an executable submitting `form` cannot pass over MCP: every field is a file field
    /// MCP cannot fill, or a required one is.
    pub fn unfillable_reason(&self, form: Option<&FormBuilder>, validated: bool) -> Option<String> {
        let form = form?;
        let (fields, rules) = self.form_shape(form);
        let shape = describe_fields(&fields, &rules, self.call.files());
        if shape.described.is_empty() && !shape.excluded.is_empty() {
            return Some(
                "every field of its form is a file field MCP cannot fill (see its excludedFields)"
                    .into(),
            );
        }
        if !validated || shape.required.is_empty() {
            return None;
        }
        let names: Vec<String> = shape
            .required
            .iter()
            .map(|(n, _)| format!("\"{n}\""))
            .collect();
        let mut kinds: Vec<&str> = Vec::new();
        for (_, kind) in &shape.required {
            if !kinds.contains(&kind.as_str()) {
                kinds.push(kind);
            }
        }
        let (noun, verb) = if names.len() == 1 {
            ("field", "is")
        } else {
            ("fields", "are")
        };
        Some(format!(
            "{noun} {} {verb} required and cannot be filled over MCP ({})",
            names.join(", "),
            kinds.join(", ")
        ))
    }

    /// Refuses a changed file field (an agent may only echo its stored value, or send
    /// `{url}` where the server fetches them) and a richtext document the editor could not open.
    pub fn assert_sendable(
        &self,
        form: &FormBuilder,
        input: &Map<String, Value>,
    ) -> ToolResult<()> {
        let files = self.call.files();
        let stored = Value::Object(form.seeded_record());
        let input_value = Value::Object(input.clone());
        let (fields, _) = self.form_shape(form);
        let mut changed = Vec::new();
        for (key, field) in &fields {
            if field.kind() == "richtext" {
                richtext::assert_documents(field, key, &input_value)?;
            }
            if !FILE_KINDS.contains(&field.kind()) {
                continue;
            }
            let remote = !excludes_kind(field.kind(), files);
            for (path, value) in sent_at(key, &input_value) {
                let before = data_get(&stored, &path).cloned().unwrap_or(Value::Null);
                if !unchanged_file(&value, &before, remote) {
                    changed.push(path);
                }
            }
        }
        if !changed.is_empty() {
            return Err(agent_err!(
                "Send a file field as {{url}} or its current value; fields listed in excludedFields only as their current value: {}.",
                changed.join(", ")
            ));
        }
        Ok(())
    }
}

fn push_keyed(out: &mut Fields, prefix: &str, field: &FieldBuilder) {
    let key = format!("{prefix}{}", field.name());
    out.push((key.clone(), field.clone()));
    for nested in field.nested_fields.iter().filter(|f| f.is_included()) {
        push_keyed(out, &format!("{key}.*."), nested);
    }
}

fn find_kind(value: &Value, kind: &str) -> bool {
    match value {
        Value::Array(items) => items.iter().any(|v| find_kind(v, kind)),
        Value::Object(node) => {
            node.get("kind").and_then(Value::as_str) == Some(kind)
                || node.values().any(|v| find_kind(v, kind))
        }
        _ => false,
    }
}

/// Described fields, excluded ones, and the required ones among the excluded (key, kind).
#[derive(Default)]
pub(crate) struct Shape {
    pub described: Vec<Value>,
    pub excluded: Vec<Value>,
    pub required: Vec<(String, String)>,
}

/// Lists fields keyed as [`Surface::form_shape`] keys them; file fields MCP cannot fill go
/// to `excluded`.
pub(crate) fn describe_fields(fields: &Fields, rules: &Rules, files: bool) -> Shape {
    let mut shape = Shape::default();
    let mut row_mandatory: HashMap<&str, bool> = HashMap::new();
    for (key, field) in fields {
        let mandatory = match key.rfind(".*.") {
            Some(cut) => row_mandatory.get(&key[..cut]).copied().unwrap_or(false),
            None => true,
        };
        let kind = field.kind();
        if excludes_kind(kind, files) {
            let reason = if kind == "upload" {
                "upload fields need the MCP server's fetch_remote to be filled over MCP".to_string()
            } else {
                format!("{kind} fields cannot be filled over MCP")
            };
            shape
                .excluded
                .push(json!({ "name": key, "kind": kind, "reason": reason }));
            if mandatory && is_required_key(key, rules) {
                shape.required.push((key.clone(), kind.to_string()));
            }
            continue;
        }
        let options = field.clone().into_node().options;
        let min_items = options.get("minItems").and_then(Value::as_u64).unwrap_or(0);
        let required = rules
            .get(key)
            .is_some_and(|l| l.iter().any(|r| r == "required"));
        row_mandatory.insert(key, mandatory && (required || min_items > 0));
        let container = fields
            .iter()
            .any(|(k, _)| k.starts_with(&format!("{key}.*.")));
        shape
            .described
            .push(describe_field(field, key, &options, rules, !container));
    }
    shape
}

fn is_required_key(name: &str, rules: &Rules) -> bool {
    rules.iter().any(|(key, list)| {
        (key == name || key.starts_with(&format!("{name}.")))
            && list.iter().any(|r| r == "required")
            && !list.iter().any(|r| r == "sometimes")
    })
}

/// The node types the richtext editor registers.
pub(crate) const RICHTEXT_NODE_TYPES: [&str; 18] = [
    "paragraph",
    "text",
    "linebreak",
    "tab",
    "heading",
    "quote",
    "list",
    "listitem",
    "code",
    "code-highlight",
    "link",
    "autolink",
    "table",
    "tablerow",
    "tablecell",
    "horizontalrule",
    "embed",
    "image",
];

fn describe_field(
    field: &FieldBuilder,
    name: &str,
    options: &Map<String, Value>,
    rules: &Rules,
    nested: bool,
) -> Value {
    let mut out = Map::new();
    out.insert("name".into(), json!(name));
    out.insert("kind".into(), json!(field.kind()));
    if let Some(label) = field.label_text() {
        out.insert("label".into(), json!(label));
    }
    if let Some(help) = options
        .get("helperText")
        .and_then(Value::as_str)
        .filter(|h| !h.is_empty())
    {
        out.insert("help".into(), json!(help));
    }
    if let Some(list) = rules.get(name).filter(|l| !l.is_empty()) {
        out.insert("rules".into(), json!(list));
    }
    if nested {
        let prefix = format!("{name}.");
        let sub: Map<String, Value> = rules
            .iter()
            .filter(|(key, _)| key.starts_with(&prefix))
            .map(|(key, list)| (key.clone(), json!(list)))
            .collect();
        if !sub.is_empty() {
            out.insert("nestedRules".into(), Value::Object(sub));
        }
    }
    if let Some(mask) = options.get("mask").and_then(Value::as_str) {
        out.insert("mask".into(), json!(mask));
    }
    if let Some(deps) = options
        .get("dependsOn")
        .and_then(Value::as_array)
        .filter(|d| !d.is_empty())
    {
        out.insert("dependsOn".into(), Value::Array(deps.clone()));
    }
    if let Some(choices) = options_of(field, options) {
        out.insert("options".into(), choices);
    }
    if FILE_KINDS.contains(&field.kind()) {
        describe_file(&mut out, field, options);
    }
    if field.is_translatable() {
        out.insert("translatable".into(), json!(true));
    }
    if field.kind() == "richtext" {
        out.insert("nodes".into(), json!(RICHTEXT_NODE_TYPES));
        let embeds = describe_embeds(options);
        if !embeds.is_empty() {
            out.insert("embeds".into(), Value::Array(embeds));
        }
    }
    Value::Object(out)
}

/// A file field's `{url}` value, its accepted types and whether it takes several.
fn describe_file(out: &mut Map<String, Value>, field: &FieldBuilder, options: &Map<String, Value>) {
    out.insert("value".into(), json!("{url}"));
    match options.get("accept") {
        Some(Value::String(accept)) => {
            let list: Vec<&str> = accept
                .split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .collect();
            out.insert("accept".into(), json!(list));
        }
        Some(accept) if !accept.is_null() => {
            out.insert("accept".into(), accept.clone());
        }
        _ => {}
    }
    if field.is_multiple() {
        out.insert("multiple".into(), json!(true));
    }
}

/// A richtext field's embeds from its wire options: each kind with its fields. A file
/// field inside an embed stays excluded: only a form's own fields take `{url}`.
fn describe_embeds(options: &Map<String, Value>) -> Vec<Value> {
    let Some(embeds) = options.get("embeds").and_then(Value::as_array) else {
        return Vec::new();
    };
    embeds.iter().map(describe_embed).collect()
}

/// One embed kind with its fields; file fields are listed as excluded instead.
fn describe_embed(embed: &Value) -> Value {
    let mut fields = Vec::new();
    let mut excluded = Vec::new();
    for field in embed
        .get("fields")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = field.get("name").cloned().unwrap_or(Value::Null);
        let kind = field
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if FILE_KINDS.contains(&kind) {
            excluded.push(json!({
                "name": name,
                "kind": kind,
                "reason": "a file inside a richtext embed cannot be sent as {url} over MCP",
            }));
            continue;
        }
        fields.push(describe_embed_field(field, name, kind));
    }
    let mut entry = Map::new();
    entry.insert(
        "kind".into(),
        embed.get("kind").cloned().unwrap_or(Value::Null),
    );
    if let Some(label) = embed.get("label") {
        entry.insert("label".into(), label.clone());
    }
    entry.insert("fields".into(), Value::Array(fields));
    if !excluded.is_empty() {
        entry.insert("excludedFields".into(), Value::Array(excluded));
    }
    Value::Object(entry)
}

/// An embed's non-file field: name, kind, label, help and its choices.
fn describe_embed_field(field: &Value, name: Value, kind: &str) -> Value {
    let opts = field.get("options").cloned().unwrap_or(json!({}));
    let mut entry = Map::new();
    entry.insert("name".into(), name);
    entry.insert("kind".into(), json!(kind));
    for (wire, key) in [("label", "label"), ("helperText", "help")] {
        if let Some(v) = opts.get(wire).filter(|v| !v.is_null()) {
            entry.insert(key.into(), v.clone());
        }
    }
    if let Some(list) = opts.get("options").and_then(Value::as_array) {
        entry.insert("options".into(), Value::Array(option_pairs(list)));
    }
    Value::Object(entry)
}

fn option_pairs(list: &[Value]) -> Vec<Value> {
    list.iter()
        .map(|o| json!({ "value": o.get("value").cloned().unwrap_or(Value::Null), "label": o.get("label").cloned().unwrap_or(Value::Null) }))
        .collect()
}

/// A field's choices as `{value, label}`, `"dynamic"` when `query()` serves them, `None`
/// when free-form.
pub(crate) fn options_of(field: &FieldBuilder, options: &Map<String, Value>) -> Option<Value> {
    if let Some(list) = options.get("options").and_then(Value::as_array) {
        return Some(Value::Array(option_pairs(list)));
    }
    is_served(field).then(|| json!("dynamic"))
}

/// Whether the options endpoints answer for `field` (a database or closure search).
pub(crate) fn is_served(field: &FieldBuilder) -> bool {
    field.options_rows.is_some() || field.options_query.is_some()
}

/// What a filter's value looks like, by its kind.
fn filter_value_shape(field: &FieldBuilder) -> &'static str {
    match field.kind() {
        "daterange" => r#"{"from": "Y-m-d", "to": "Y-m-d"}, either bound optional"#,
        "boolean" | "checkbox" => "boolean",
        _ => "a value, or an array of values a row matches any of",
    }
}

/// A table filter: its name, kind, value shape, label and choices.
fn describe_filter(field: &FieldBuilder) -> Value {
    let options = field.clone().into_node().options;
    let mut entry = Map::new();
    entry.insert("name".into(), json!(field.name()));
    entry.insert("kind".into(), json!(field.kind()));
    entry.insert("value".into(), json!(filter_value_shape(field)));
    if let Some(label) = field.label_text() {
        entry.insert("label".into(), json!(label));
    }
    if let Some(choices) = options_of(field, &options) {
        entry.insert("options".into(), choices);
    }
    Value::Object(entry)
}

/// `search()`'s description of a table; `sortable` includes the default-sort field.
pub(crate) fn describe_table(table: &TableBuilder) -> Map<String, Value> {
    let mut sortable: Vec<String> = table
        .meta_columns()
        .filter(|c| c.sortable)
        .map(|c| c.name.clone())
        .collect();
    if let Some((field, _)) = table.default_sort_spec()
        && !sortable.contains(&field)
    {
        sortable.push(field);
    }
    let filters: Vec<Value> = table.filters.iter().map(describe_filter).collect();
    let columns: Vec<Value> = table
        .value_columns()
        .map(|c| match &c.label {
            Some(label) => json!({ "name": c.name, "label": label }),
            None => json!({ "name": c.name }),
        })
        .collect();
    let column_search: Vec<&str> = table
        .meta_columns()
        .filter(|c| c.column_searchable)
        .map(|c| c.name.as_str())
        .collect();
    let tabs: Vec<&str> = table.tabs.iter().map(|t| t.name.as_str()).collect();
    let mut out = Map::new();
    out.insert("table".into(), json!(table.name));
    out.insert("columns".into(), Value::Array(columns));
    out.insert(
        "pagination".into(),
        json!({ "perPage": table.default_per_page(), "options": table.per_page_options() }),
    );
    let search = table.search_fields();
    for (key, list) in [
        (
            "search",
            search.iter().map(String::as_str).collect::<Vec<_>>(),
        ),
        ("columnSearch", column_search),
        ("tabs", tabs),
        ("sortable", sortable.iter().map(String::as_str).collect()),
    ] {
        if !list.is_empty() {
            out.insert(key.into(), json!(list));
        }
    }
    if !filters.is_empty() {
        out.insert("filters".into(), Value::Array(filters));
    }
    out
}

/// Whether a file field's value keeps what is stored: the same value, or (remote) every
/// stored entry kept or replaced by a `{url}`, new `{url}` entries beside them. Dropping a
/// stored entry is a change.
pub(crate) fn unchanged_file(value: &Value, stored: &Value, remote: bool) -> bool {
    if canonical(value) == canonical(stored) || (remote && is_remote(value)) {
        return true;
    }
    if !remote {
        return false;
    }
    let (Some(after), before) = (keyed(value), keyed(stored)) else {
        return false;
    };
    if before.is_none() && !stored.is_null() {
        return false;
    }
    let before = before.unwrap_or_default();
    if before.keys().any(|key| !after.contains_key(key)) {
        return false;
    }
    after
        .iter()
        .all(|(key, entry)| unchanged_file(entry, before.get(key).unwrap_or(&Value::Null), true))
}

/// A value with numbers as strings and keys sorted, so `"12"` matches a stored `12` and
/// nothing looser does.
fn canonical(value: &Value) -> String {
    fn walk(value: &Value) -> Value {
        match value {
            Value::Number(n) => Value::String(n.to_string()),
            Value::Array(items) => Value::Array(items.iter().map(walk).collect()),
            Value::Object(map) => {
                let sorted: BTreeMap<&String, Value> =
                    map.iter().map(|(k, v)| (k, walk(v))).collect();
                json!(sorted)
            }
            other => other.clone(),
        }
    }
    walk(value).to_string()
}

/// A list or object by key; `None` for a scalar.
fn keyed(value: &Value) -> Option<BTreeMap<String, Value>> {
    match value {
        Value::Object(map) => Some(map.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
        Value::Array(items) => Some(
            items
                .iter()
                .enumerate()
                .map(|(i, v)| (i.to_string(), v.clone()))
                .collect(),
        ),
        _ => None,
    }
}

const SEARCH_DESCRIPTION: &str = r#"Discover what you can do in this admin panel. Without arguments: an index of every page you may
open, with the executable ids (actions/forms) and table names of pages that take no params. With
`page` (+ `params` for a page whose path has params, e.g. a record id, as strings): that page's
executables with their arguments, and its tables. Each executable lists its `needs`
(form/row/selection) and form fields with Laravel validation rules and `help` text;
a `translatable` field takes an object keyed by locale (see its nestedRules).
Pass `values: true` to get each form's current data as `values`; do that before an edit: build
it from `values`, not from query() rows, which are formatted for display.
A field you omit is absent from the handler's input; resend `values` for fields you keep.
A container's row fields follow it as `name.*.child`; send rows as a list of objects.
Fields listed in a form's `excludedFields` cannot be changed: omit them, or send the value `values`
holds (a repeater row resent whole, at its stored position); execute() refuses any other value.
A richtext value is a Lexical editor state {root: {type: "root", children: [...]}} built from the
node types in its `nodes`; copy the node shape from `values`, the error names a missing key. An
`embeds` entry is a root child {type: "embed", version: 1, id (unique), kind, data} whose
`data` fills that kind's `fields`.
A field with `options: "dynamic"` lists its choices through query() (`executable` + `field`, with
`deps` for the names in its `dependsOn`). A `mask` formats a text value: 9 digit, a letter, * letter
or digit, any other character literal; send the value as the mask formats it, literals included."#;

const QUERY_DESCRIPTION: &str = r#"Read rows of a table found by search(). A row is what the admin table receives: its key
(`_key`) and its visible columns, formatted; no other record attributes.
Pass a row unchanged as `row` to execute() for a row action, or keys as `selection`. Filters take
the value shape search() states per filter; search, columnSearch, filters, tabs, sort and perPage
accept only what search() listed for that table, and anything else is refused.
For a field or filter whose options are "dynamic", the same tool lists its choices: pass
`executable` + `field` (a form field) or `table` + `filter`, with an optional `search` text and
`deps` ({parent: value} for every name in the field's dependsOn). Returns {options: [{value,
label}]}, capped like the UI's type-ahead: narrow with search."#;

const EXECUTE_DESCRIPTION: &str = r#"Run an executable found by search(), with the user's own permissions. Pass `params` (the route
params of the page the executable lives on, for every executable of that page) and what it `needs`: `form` (field values), `row` (a row from query(),
unchanged: it must keep its `_key`) or `selection` (the rows' `_key` values). A call missing what it needs is
refused. An upload field search() lists takes {"url": "https://…"} (the server downloads and stores
the file) or its current value; a multiple one a list mixing both.
Invalid input returns validation errors and runs no handler (a file already fetched from a {url}
stays stored, as a browser upload does);
every error is JSON {message, errors?}. Returns the effects the UI would show; a redirect
effect carries the `page`/`params` it opens so you can search() it next."#;

fn string(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn object(description: &str) -> Value {
    json!({ "type": "object", "description": description })
}

fn integer(description: &str) -> Value {
    json!({ "type": "integer", "description": description })
}

/// The panel tools as `tools/list` lists them.
pub(crate) fn tool_list() -> Vec<Value> {
    vec![
        json!({
            "name": "search",
            "description": SEARCH_DESCRIPTION,
            "inputSchema": { "type": "object", "properties": {
                "page": string("Page id (its path) from a previous search()."),
                "params": object(r#"Route params of the page as strings, e.g. {"post": "12"}."#),
                "values": { "type": "boolean", "description": "With `page`: include each form's current `values`." },
            } },
            "annotations": { "readOnlyHint": true },
        }),
        json!({
            "name": "query",
            "description": QUERY_DESCRIPTION,
            "inputSchema": { "type": "object", "required": ["page"], "properties": {
                "page": string("Page id."),
                "table": string("Table name from search(): its rows, or with filter its options."),
                "executable": string("Executable id whose form holds field, for an options lookup."),
                "field": string("Field name as search() lists it, for an options lookup."),
                "filter": string("Filter name of table, for an options lookup."),
                "deps": object("Parent values for a field's dependsOn: {parent: value}."),
                "params": object("Route params of the page, values as strings."),
                "pageNumber": integer("1-based page of results."),
                "perPage": integer("One of the table's pagination options."),
                "search": string("Table-wide search, or the option search of a lookup."),
                "columnSearch": object("Per-column search: {column: text}."),
                "filters": object("Filter values keyed by filter name."),
                "tab": string("Filter tab name."),
                "sort": string("Sortable column name."),
                "dir": { "type": "string", "enum": ["asc", "desc"] },
            } },
            "annotations": { "readOnlyHint": true },
        }),
        json!({
            "name": "execute",
            "description": EXECUTE_DESCRIPTION,
            "inputSchema": { "type": "object", "required": ["id"], "properties": {
                "id": string(r#"Executable id "{page}:{name}" from search()."#),
                "params": object("Route params of the page, values as strings."),
                "form": object("Field values, for a form or an action that needs form."),
                "row": object("A row returned by query(), for a row action."),
                "selection": {
                    "type": "array", "items": { "type": "string" },
                    "description": "Row keys as strings, for a bulk action; integer keys are passed on as integers.",
                },
            } },
            "annotations": { "readOnlyHint": false, "destructiveHint": true },
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_field_may_keep_its_stored_entries_beside_new_urls() {
        let stored = json!(["a.png", "b.png"]);
        let url = json!({ "url": "https://example.com/c.png" });
        assert!(unchanged_file(&json!(["a.png", "b.png"]), &stored, false));
        assert!(unchanged_file(&json!(["a.png", url, url]), &stored, true));
        // Dropping or swapping a stored entry is a change.
        assert!(!unchanged_file(&json!(["a.png"]), &stored, true));
        assert!(!unchanged_file(
            &json!(["a.png", "other.png"]),
            &stored,
            true
        ));
        assert!(!unchanged_file(&json!(["a.png", url]), &stored, false));
        // A number matches its stored text; nothing looser does.
        assert!(unchanged_file(&json!(12), &json!("12"), false));
        assert!(!unchanged_file(&json!(true), &json!("1"), false));
    }
}
