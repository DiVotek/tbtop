use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::{Map, Number, Value};

use super::blocks::TextBlock;
use super::cond::Cond;
use super::node::{ColumnsSpec, IntoNode, Node, collect_children};
use super::rules::{IntoRuleStrings, Rule, append_rules, cond_to_required_rule, to_constraints};

/// All 26 wire field kinds defined in `packages/contracts/structure.schema.json`.
pub const FIELD_KINDS: &[&str] = &[
    "text",
    "textarea",
    "password",
    "otp",
    "number",
    "date",
    "datetime",
    "time",
    "daterange",
    "boolean",
    "checkbox",
    "checkboxlist",
    "radio",
    "togglebuttons",
    "slider",
    "select",
    "tags",
    "colorpicker",
    "keyvalue",
    "slug",
    "upload",
    "media",
    "relation",
    "repeater",
    "richtext",
    "in",
];

const INPUT_MODES: &[&str] = &[
    "none", "text", "decimal", "numeric", "tel", "search", "email", "url",
];

/// Option entry for `select`, `radio`, `checkboxlist`, `togglebuttons`, and `in` filters.
#[derive(Debug, Clone)]
pub struct FieldOption {
    pub value: String,
    pub label: String,
    pub description: Option<String>,
    pub disabled: Option<bool>,
    pub display: Option<Map<String, Value>>,
}

impl FieldOption {
    pub fn new(value: impl ToString, label: impl Into<String>) -> Self {
        Self {
            value: value.to_string(),
            label: label.into(),
            description: None,
            disabled: None,
            display: None,
        }
    }

    pub fn description(mut self, desc: impl Into<String>) -> Self {
        self.description = Some(desc.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = Some(disabled);
        self
    }

    pub fn display_image(mut self, image: impl Into<String>, subtitle: Option<&str>) -> Self {
        let mut d = Map::new();
        d.insert("image".into(), Value::String(image.into()));
        if let Some(sub) = subtitle {
            d.insert("subtitle".into(), Value::String(sub.into()));
        }
        self.display = Some(d);
        self
    }

    pub fn display_html(mut self, html: impl Into<String>) -> Self {
        let mut d = Map::new();
        d.insert("html".into(), Value::String(html.into()));
        self.display = Some(d);
        self
    }

    pub fn to_value(self) -> Value {
        let mut m = Map::new();
        m.insert("value".into(), Value::String(self.value));
        m.insert("label".into(), Value::String(self.label));
        if let Some(desc) = self.description {
            m.insert("description".into(), Value::String(desc));
        }
        if let Some(dis) = self.disabled {
            m.insert("disabled".into(), Value::Bool(dis));
        }
        if let Some(disp) = self.display {
            m.insert("display".into(), Value::Object(disp));
        }
        Value::Object(m)
    }
}

/// Disabled date range entry for `daterange`.
#[derive(Debug, Clone)]
pub struct DisabledRange {
    pub from: Option<String>,
    pub to: Option<String>,
}

impl DisabledRange {
    pub fn new(from: Option<&str>, to: Option<&str>) -> Self {
        Self {
            from: from.map(String::from),
            to: to.map(String::from),
        }
    }

    pub fn to_value(self) -> Value {
        let mut m = Map::new();
        m.insert(
            "from".into(),
            self.from.map(Value::String).unwrap_or(Value::Null),
        );
        m.insert(
            "to".into(),
            self.to.map(Value::String).unwrap_or(Value::Null),
        );
        Value::Object(m)
    }
}

/// Embeddable block definition for `richtext`.
#[derive(Debug, Clone)]
pub struct Embed {
    kind: String,
    label: Option<String>,
    icon: Option<String>,
    summary: Option<String>,
    fields: Vec<FieldBuilder>,
}

impl Embed {
    pub fn make(kind: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            label: None,
            icon: None,
            summary: None,
            fields: Vec::new(),
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn summary(mut self, field: impl Into<String>) -> Self {
        self.summary = Some(field.into());
        self
    }

    pub fn fields(mut self, fields: impl IntoIterator<Item = impl Into<FieldBuilder>>) -> Self {
        self.fields = fields.into_iter().map(Into::into).collect();
        self
    }

    pub fn to_value(self) -> Value {
        let mut m = Map::new();
        m.insert("kind".into(), Value::String(self.kind));
        if let Some(l) = self.label {
            m.insert("label".into(), Value::String(l));
        }
        if let Some(i) = self.icon {
            m.insert("icon".into(), Value::String(i));
        }
        if let Some(s) = self.summary {
            m.insert("summary".into(), Value::String(s));
        }
        m.insert("fields".into(), Value::Array(collect_children(self.fields)));
        Value::Object(m)
    }
}

pub type OptionsQueryFn = Arc<
    dyn Fn(String, Map<String, Value>) -> Pin<Box<dyn Future<Output = Vec<FieldOption>> + Send>>
        + Send
        + Sync,
>;
pub type OptionsLoadFn = Arc<
    dyn Fn(Vec<Value>, Map<String, Value>) -> Pin<Box<dyn Future<Output = Vec<FieldOption>> + Send>>
        + Send
        + Sync,
>;
pub type CreatableFn =
    Arc<dyn Fn(Map<String, Value>) -> Pin<Box<dyn Future<Output = Value> + Send>> + Send + Sync>;
pub type DisabledRangesFn = Arc<dyn Fn(&Map<String, Value>) -> Vec<DisabledRange> + Send + Sync>;

/// Fluent builder for all 26 wire field kinds, with Rust-idiomatic per-field validation rules.
#[derive(Clone)]
pub struct FieldBuilder {
    pub kind: String,
    pub name: String,
    options: Map<String, Value>,
    meta: Map<String, Value>,
    rules: Vec<String>,
    image_opts: Map<String, Value>,
    crop_opts: Map<String, Value>,
    included: bool,
    pub options_query: Option<OptionsQueryFn>,
    pub options_load: Option<OptionsLoadFn>,
    pub create_handler: Option<CreatableFn>,
    pub create_fields: Vec<FieldBuilder>,
    pub disabled_ranges_fn: Option<DisabledRangesFn>,
    pub nested_fields: Vec<FieldBuilder>,
}

impl std::fmt::Debug for FieldBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FieldBuilder")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("options", &self.options)
            .field("rules", &self.rules)
            .finish()
    }
}

impl FieldBuilder {
    pub fn new(kind: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            name: name.into(),
            options: Map::new(),
            meta: Map::new(),
            rules: Vec::new(),
            image_opts: Map::new(),
            crop_opts: Map::new(),
            included: true,
            options_query: None,
            options_load: None,
            create_handler: None,
            create_fields: Vec::new(),
            disabled_ranges_fn: None,
            nested_fields: Vec::new(),
        }
    }

    pub fn field_rules(&self) -> &[String] {
        &self.rules
    }

    pub fn set(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.options.insert(key.into(), value.into());
        self
    }

    pub fn label(self, label: impl Into<String>) -> Self {
        self.set("label", Value::String(label.into()))
    }

    pub fn placeholder(self, placeholder: impl Into<Value>) -> Self {
        let v = placeholder.into();
        if let Value::Object(ref map) = v {
            for val in map.values() {
                assert!(
                    val.is_string(),
                    "placeholder map must have locale keys and string values"
                );
            }
        }
        self.set("placeholder", v)
    }

    pub fn helper_text(self, text: impl Into<String>) -> Self {
        self.set("helperText", Value::String(text.into()))
    }

    pub fn tooltip(self, text: impl Into<String>) -> Self {
        self.set("tooltip", Value::String(text.into()))
    }

    pub fn default_value(self, value: impl Into<Value>) -> Self {
        self.set("default", value.into())
    }

    pub fn prefix(self, text: impl Into<String>) -> Self {
        self.set("prefix", TextBlock::new(text).into_node().to_value())
    }

    pub fn suffix(self, text: impl Into<String>) -> Self {
        self.set("suffix", TextBlock::new(text).into_node().to_value())
    }

    pub fn required(mut self) -> Self {
        self.options.insert("required".into(), Value::Bool(true));
        append_rules(&mut self.rules, vec!["required".into()]);
        self
    }

    pub fn nullable(mut self) -> Self {
        append_rules(&mut self.rules, vec!["nullable".into()]);
        self
    }

    /// Adds a single Rust-idiomatic [`Rule`].
    pub fn rule(mut self, rule: Rule) -> Self {
        append_rules(&mut self.rules, vec![rule.to_rule_string()]);
        self
    }

    /// Adds typed [`Rule`]s, arrays of rules, or pipe-delimited Laravel rule strings.
    pub fn rules(mut self, rules: impl IntoRuleStrings) -> Self {
        let parsed = rules.into_rule_strings(&self.name);
        append_rules(&mut self.rules, parsed);
        self
    }

    pub fn email(self) -> Self {
        self.rule(Rule::Email)
    }

    pub fn url(self) -> Self {
        self.rule(Rule::Url)
    }

    pub fn integer(self) -> Self {
        self.rule(Rule::Integer)
    }

    pub fn numeric(self) -> Self {
        self.rule(Rule::Numeric)
    }

    pub fn min(mut self, n: impl Into<f64>) -> Self {
        let v = n.into();
        if self.kind == "slider" || self.kind == "number" {
            self.options.insert("min".into(), num_value(v));
        } else {
            append_rules(&mut self.rules, vec![Rule::Min(v).to_rule_string()]);
        }
        self
    }

    pub fn max(mut self, n: impl Into<f64>) -> Self {
        let v = n.into();
        if self.kind == "slider" || self.kind == "number" {
            self.options.insert("max".into(), num_value(v));
        } else {
            append_rules(&mut self.rules, vec![Rule::Max(v).to_rule_string()]);
        }
        self
    }

    pub fn step(self, step: impl Into<f64>) -> Self {
        self.set("step", num_value(step.into()))
    }

    pub fn length(self, length: usize) -> Self {
        self.set("length", Value::Number((length as u64).into()))
    }

    pub fn mask(self, mask: impl Into<String>) -> Self {
        self.set("mask", Value::String(mask.into()))
    }

    pub fn input_mode(self, mode: &str) -> Self {
        assert!(
            INPUT_MODES.contains(&mode),
            "{}::inputMode() expects one of {}, got \"{mode}\".",
            self.kind,
            INPUT_MODES.join(", ")
        );
        self.set("inputMode", Value::String(mode.into()))
    }

    pub fn inline(self) -> Self {
        self.set("inline", Value::Bool(true))
    }

    pub fn boolean_options(self) -> Self {
        self.options([FieldOption::new("1", "Yes"), FieldOption::new("0", "No")])
    }

    pub fn options(self, items: impl IntoIterator<Item = FieldOption>) -> Self {
        let arr: Vec<Value> = items.into_iter().map(FieldOption::to_value).collect();
        self.set("options", Value::Array(arr))
    }

    pub fn multiple(self) -> Self {
        self.set("multiple", Value::Bool(true))
    }

    pub fn searchable(self) -> Self {
        self.set("searchable", Value::Bool(true))
    }

    pub fn translatable(self) -> Self {
        self.set("translatable", Value::Bool(true))
    }

    pub fn from_field(self, field: impl Into<String>) -> Self {
        self.set("fromField", Value::String(field.into()))
    }

    pub fn minute_step(self, step: u32) -> Self {
        self.set("minuteStep", Value::Number(step.into()))
    }

    pub fn seconds(self) -> Self {
        self.set("seconds", Value::Bool(true))
    }

    pub fn second_step(self, step: u32) -> Self {
        self.set("secondStep", Value::Number(step.into()))
    }

    pub fn depends_on(self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let arr: Vec<Value> = fields
            .into_iter()
            .map(|f| Value::String(f.into()))
            .collect();
        self.set("dependsOn", Value::Array(arr))
    }

    pub fn disabled_ranges(
        mut self,
        f: impl Fn(&Map<String, Value>) -> Vec<DisabledRange> + Send + Sync + 'static,
    ) -> Self {
        self.disabled_ranges_fn = Some(Arc::new(f));
        self
    }

    pub fn embeds(self, embeds: impl IntoIterator<Item = Embed>) -> Self {
        self.set(
            "embeds",
            Value::Array(embeds.into_iter().map(Embed::to_value).collect()),
        )
    }

    // Upload options
    pub fn disk(self, disk: impl Into<String>) -> Self {
        self.set("disk", Value::String(disk.into()))
    }

    pub fn directory(self, dir: impl Into<String>) -> Self {
        self.set("directory", Value::String(dir.into()))
    }

    pub fn visibility(self, visibility: impl Into<String>) -> Self {
        self.set("visibility", Value::String(visibility.into()))
    }

    pub fn accept(self, accept: impl Into<String>) -> Self {
        self.set("accept", Value::String(accept.into()))
    }

    pub fn max_size(self, bytes: u64) -> Self {
        self.set("maxSize", Value::Number(bytes.into()))
    }

    pub fn max_files(self, count: u64) -> Self {
        self.set("maxFiles", Value::Number(count.into()))
    }

    pub fn reorderable(self) -> Self {
        self.set("reorderable", Value::Bool(true))
    }

    pub fn convert_to(mut self, format: impl Into<String>) -> Self {
        self.image_opts
            .insert("convertTo".into(), Value::String(format.into()));
        self
    }

    pub fn quality(mut self, quality: u8) -> Self {
        self.image_opts
            .insert("quality".into(), Value::Number(quality.into()));
        self
    }

    pub fn crop_aspects(mut self, aspects: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.crop_opts.insert(
            "aspects".into(),
            Value::Array(
                aspects
                    .into_iter()
                    .map(|s| Value::String(s.into()))
                    .collect(),
            ),
        );
        self
    }

    pub fn crop_circle(mut self) -> Self {
        self.crop_opts
            .insert("shape".into(), Value::String("round".into()));
        self
    }

    // Relation / Select async & creatable
    pub fn label_key(self, key: impl Into<String>) -> Self {
        self.set("labelKey", Value::String(key.into()))
    }

    pub fn query(
        mut self,
        f: impl Fn(&str, &Map<String, Value>) -> Vec<FieldOption> + Send + Sync + 'static,
    ) -> Self {
        let f = Arc::new(f);
        self.options_query = Some(Arc::new(move |search, deps| {
            let f = Arc::clone(&f);
            Box::pin(async move { f(&search, &deps) })
        }));
        self
    }

    pub fn query_async<Fut>(
        mut self,
        f: impl Fn(String, Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Vec<FieldOption>> + Send + 'static,
    {
        let f = Arc::new(f);
        self.options_query = Some(Arc::new(move |search, deps| {
            let f = Arc::clone(&f);
            Box::pin(async move { f(search, deps).await })
        }));
        self
    }

    /// Hydrates selected option label(s) from stored value(s) (`{ value }` / `{ values }` POST requests).
    pub fn on_load(
        mut self,
        f: impl Fn(&[Value], &Map<String, Value>) -> Vec<FieldOption> + Send + Sync + 'static,
    ) -> Self {
        let f = Arc::new(f);
        self.options_load = Some(Arc::new(move |vals, deps| {
            let f = Arc::clone(&f);
            Box::pin(async move { f(&vals, &deps) })
        }));
        self
    }

    pub fn on_load_async<Fut>(
        mut self,
        f: impl Fn(Vec<Value>, Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Vec<FieldOption>> + Send + 'static,
    {
        let f = Arc::new(f);
        self.options_load = Some(Arc::new(move |vals, deps| {
            let f = Arc::clone(&f);
            Box::pin(async move { f(vals, deps).await })
        }));
        self
    }

    pub fn creatable(
        self,
        fields: impl IntoIterator<Item = impl Into<FieldBuilder>>,
        handler: impl Fn(&Map<String, Value>) -> Value + Send + Sync + 'static,
    ) -> Self {
        let handler = Arc::new(handler);
        self.creatable_async(fields, move |data| {
            let h = Arc::clone(&handler);
            async move { h(&data) }
        })
    }

    pub fn creatable_async<Fut>(
        mut self,
        fields: impl IntoIterator<Item = impl Into<FieldBuilder>>,
        handler: impl Fn(Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Value> + Send + 'static,
    {
        let collected: Vec<FieldBuilder> = fields.into_iter().map(Into::into).collect();
        for f in &collected {
            assert_ne!(
                f.name, "deps",
                "creatable mini-form field cannot be named \"deps\""
            );
        }
        let mut create = Map::new();
        create.insert(
            "fields".into(),
            Value::Array(collect_children(collected.clone())),
        );
        self.options.insert("create".into(), Value::Object(create));
        self.create_fields = collected;
        let handler = Arc::new(handler);
        self.create_handler = Some(Arc::new(move |data| {
            let h = Arc::clone(&handler);
            Box::pin(async move { h(data).await })
        }));
        self
    }

    // Repeater options
    pub fn min_items(self, n: u64) -> Self {
        self.set("minItems", Value::Number(n.into()))
    }

    pub fn max_items(self, n: u64) -> Self {
        self.set("maxItems", Value::Number(n.into()))
    }

    pub fn default_items(self, n: u64) -> Self {
        self.set("defaultItems", Value::Number(n.into()))
    }

    pub fn collapsible(self) -> Self {
        self.set("collapsible", Value::Bool(true))
    }

    pub fn summary(self, field: impl Into<String>) -> Self {
        self.set("summary", Value::String(field.into()))
    }

    pub fn fields(mut self, fields: impl IntoIterator<Item = impl Into<FieldBuilder>>) -> Self {
        let list: Vec<FieldBuilder> = fields.into_iter().map(Into::into).collect();
        self.nested_fields = list.clone();
        self.options
            .insert("fields".into(), Value::Array(collect_children(list)));
        self
    }

    // Grid positioning
    pub fn column_span(self, span: impl Into<ColumnsSpec>) -> Self {
        self.set("colSpan", span.into().to_value())
    }

    pub fn column_start(self, start: impl Into<ColumnsSpec>) -> Self {
        self.set("colStart", start.into().to_value())
    }

    // Conditional meta
    pub fn hidden_if(mut self, cond: Cond) -> Self {
        self.meta.insert("hiddenIf".into(), cond.to_value());
        self
    }

    pub fn disabled_if(mut self, cond: Cond) -> Self {
        self.meta.insert("disabledIf".into(), cond.to_value());
        self
    }

    pub fn required_if(mut self, cond: Cond) -> Self {
        let server_rule = cond_to_required_rule(&cond);
        append_rules(&mut self.rules, vec![server_rule]);
        self.meta.insert("requiredIf".into(), cond.to_value());
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }

    /// Evaluates dynamic `disabledRanges` against a record (called by `FormBuilder::record`).
    pub fn materialize_with_record(mut self, record: &Map<String, Value>) -> Node {
        if let Some(ref f) = self.disabled_ranges_fn {
            let ranges = f(record);
            self.options.insert(
                "disabledRanges".into(),
                Value::Array(ranges.into_iter().map(DisabledRange::to_value).collect()),
            );
        }
        self.into_node()
    }
}

impl IntoNode for FieldBuilder {
    fn into_node(mut self) -> Node {
        let field_snapshot = self.clone();
        if !self.crop_opts.is_empty() {
            self.image_opts
                .insert("crop".into(), Value::Object(self.crop_opts));
        }
        if !self.image_opts.is_empty() {
            self.options
                .insert("image".into(), Value::Object(self.image_opts));
        }
        let constraints = to_constraints(&self.rules);
        if !constraints.is_empty() {
            self.options
                .insert("constraints".into(), Value::Object(constraints));
        }
        let mut node = Node::with_parts(self.kind, self.options, Some(self.name), self.meta)
            .when(self.included);
        if node.is_included() {
            node.attached_fields.push(field_snapshot);
        }
        node
    }
}

fn num_value(v: f64) -> Value {
    if v.fract() == 0.0 {
        Value::Number((v as i64).into())
    } else {
        Number::from_f64(v)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}
