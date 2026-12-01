use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::{Map, Number, Value};

use super::action::ActionBuilder;
use super::blocks::{BadgeSpec, TextBlock};
use super::context::RenderContext;
use super::effects::Effects;
use super::fields::{FieldBuilder, FieldOption};
use super::node::{IntoNode, Node, collect_children, icon_value};
use super::rules::{IntoRuleStrings, append_rules, to_constraints};
use super::s::Registry;

pub type RowFn = Arc<dyn Fn(&Map<String, Value>) -> Value + Send + Sync>;
pub type InlineSaveFn =
    Arc<dyn Fn(Value, Value) -> BoxFuture<'static, Result<Option<Effects>, String>> + Send + Sync>;
pub type SummaryCustomFn = Arc<dyn Fn(&[Map<String, Value>]) -> Value + Send + Sync>;
pub type TabQueryFn = Arc<dyn Fn(Value) -> Value + Send + Sync>;
pub type TableQueryFn = Arc<dyn Fn() -> Value + Send + Sync>;

/// Column summary definition (`Summary::sum`, `avg`, `min`, `max`, `count`, `using`).
#[derive(Clone)]
pub struct Summary {
    pub kind: String,
    pub label: Option<String>,
    pub custom_fn: Option<SummaryCustomFn>,
}

impl std::fmt::Debug for Summary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Summary")
            .field("kind", &self.kind)
            .field("label", &self.label)
            .finish()
    }
}

impl Summary {
    pub fn sum() -> Self {
        Self {
            kind: "sum".into(),
            label: None,
            custom_fn: None,
        }
    }

    pub fn avg() -> Self {
        Self {
            kind: "avg".into(),
            label: None,
            custom_fn: None,
        }
    }

    pub fn min() -> Self {
        Self {
            kind: "min".into(),
            label: None,
            custom_fn: None,
        }
    }

    pub fn max() -> Self {
        Self {
            kind: "max".into(),
            label: None,
            custom_fn: None,
        }
    }

    pub fn count() -> Self {
        Self {
            kind: "count".into(),
            label: None,
            custom_fn: None,
        }
    }

    pub fn using(f: impl Fn(&[Map<String, Value>]) -> Value + Send + Sync + 'static) -> Self {
        Self {
            kind: "custom".into(),
            label: None,
            custom_fn: Some(Arc::new(f)),
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("type".into(), Value::String(self.kind.clone()));
        if let Some(ref l) = self.label {
            m.insert("label".into(), Value::String(l.clone()));
        }
        Value::Object(m)
    }
}

/// Fluent builder for a table column.
#[derive(Clone)]
pub struct Column {
    pub name: String,
    pub label: Option<String>,
    pub kind: Option<String>,
    pub sortable: bool,
    pub column_searchable: bool,
    pub sticky: bool,
    pub no_wrap: bool,
    pub emphasized: bool,
    pub muted: bool,
    pub description: Option<String>,
    pub format: Option<String>,
    pub shape: Option<String>,
    pub alt: Option<String>,
    pub line_clamp: Option<u32>,
    pub width: Option<String>,
    pub copyable: Option<(String, u64)>,
    pub currency: Option<String>,
    pub export_opts: Option<Map<String, Value>>,
    pub summaries: Vec<Summary>,
    pub badge_opts: Option<Map<String, Value>>,
    pub prefix: Option<Value>,
    pub suffix: Option<Value>,
    pub editable_as: Option<String>,
    pub editable_rules: Vec<String>,
    pub editable_options: Option<Vec<Value>>,
    pub editable_input: Map<String, Value>,
    pub on_save_fn: Option<InlineSaveFn>,
    pub link_opts: Option<Map<String, Value>>,
    pub link_fn: Option<RowFn>,
    pub group_columns: Vec<Column>,
}

impl std::fmt::Debug for Column {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Column")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .finish()
    }
}

impl Column {
    pub fn make(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: None,
            kind: None,
            sortable: false,
            column_searchable: false,
            sticky: false,
            no_wrap: false,
            emphasized: false,
            muted: false,
            description: None,
            format: None,
            shape: None,
            alt: None,
            line_clamp: None,
            width: None,
            copyable: None,
            currency: None,
            export_opts: None,
            summaries: Vec::new(),
            badge_opts: None,
            prefix: None,
            suffix: None,
            editable_as: None,
            editable_rules: Vec::new(),
            editable_options: None,
            editable_input: Map::new(),
            on_save_fn: None,
            link_opts: None,
            link_fn: None,
            group_columns: Vec::new(),
        }
    }

    /// Shorthand for a plain text column `{ name: label }`.
    pub fn text(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self::make(name).label(label).kind("text")
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn kind(mut self, kind: impl Into<String>) -> Self {
        self.kind = Some(kind.into());
        self
    }

    pub fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }

    pub fn individually_searchable(mut self) -> Self {
        self.column_searchable = true;
        self
    }

    pub fn sticky(mut self) -> Self {
        self.sticky = true;
        self
    }

    pub fn no_wrap(mut self) -> Self {
        self.no_wrap = true;
        self
    }

    pub fn emphasized(mut self) -> Self {
        self.emphasized = true;
        self
    }

    pub fn muted(mut self) -> Self {
        self.muted = true;
        self
    }

    pub fn description(mut self, desc: impl Into<String>) -> Self {
        self.description = Some(desc.into());
        self
    }

    pub fn time(mut self, format: impl Into<String>) -> Self {
        self.kind = Some("time".into());
        self.format = Some(format.into());
        self
    }

    pub fn date(mut self, format: impl Into<String>) -> Self {
        self.kind = Some("date".into());
        self.format = Some(format.into());
        self
    }

    pub fn image(mut self) -> Self {
        self.kind = Some("image".into());
        self
    }

    pub fn circular(mut self) -> Self {
        self.shape = Some("circular".into());
        self
    }

    pub fn rounded(mut self) -> Self {
        self.shape = Some("rounded".into());
        self
    }

    pub fn alt(mut self, alt: impl Into<String>) -> Self {
        self.alt = Some(alt.into());
        self
    }

    pub fn color(mut self) -> Self {
        self.kind = Some("color".into());
        self
    }

    pub fn line_clamp(mut self, lines: u32) -> Self {
        self.line_clamp = Some(lines);
        self
    }

    pub fn export(mut self, label: Option<&str>, enabled: bool) -> Self {
        let mut m = Map::new();
        if let Some(l) = label {
            m.insert("label".into(), Value::String(l.into()));
        }
        if !enabled {
            m.insert("on".into(), Value::Bool(false));
        }
        self.export_opts = Some(m);
        self
    }

    pub fn money(mut self, currency: impl Into<String>) -> Self {
        self.kind = Some("money".into());
        self.currency = Some(currency.into());
        self
    }

    pub fn number(mut self) -> Self {
        self.kind = Some("number".into());
        self
    }

    pub fn summarize(mut self, summaries: impl IntoIterator<Item = Summary>) -> Self {
        self.summaries = summaries.into_iter().collect();
        self
    }

    pub fn badge(
        mut self,
        entries: impl IntoIterator<Item = (impl Into<String>, BadgeSpec)>,
    ) -> Self {
        self.kind = Some("badge".into());
        let mut colors = Map::new();
        let mut labels = Map::new();
        for (k, spec) in entries {
            let key = k.into();
            if let Some(c) = spec.color {
                colors.insert(key.clone(), Value::String(c));
            }
            if let Some(l) = spec.label {
                labels.insert(key, Value::String(l));
            }
        }
        let mut b = Map::new();
        if !colors.is_empty() {
            b.insert("colors".into(), Value::Object(colors));
        }
        if !labels.is_empty() {
            b.insert("labels".into(), Value::Object(labels));
        }
        self.badge_opts = Some(b);
        self
    }

    pub fn prefix(mut self, text: impl Into<String>) -> Self {
        self.prefix = Some(TextBlock::new(text).into_node().to_value());
        self
    }

    pub fn suffix(mut self, text: impl Into<String>) -> Self {
        self.suffix = Some(TextBlock::new(text).into_node().to_value());
        self
    }

    // Inline editable columns
    pub fn toggle(mut self) -> Self {
        self.kind = Some("boolean".into());
        self.editable_as = Some("boolean".into());
        self
    }

    pub fn text_input(mut self) -> Self {
        self.kind = Some("text".into());
        self.editable_as = Some("text".into());
        self
    }

    pub fn select_column(mut self) -> Self {
        self.kind = Some("select".into());
        self.editable_as = Some("select".into());
        self
    }

    pub fn number_input(mut self) -> Self {
        self.kind = Some("number".into());
        self.editable_as = Some("number".into());
        self
    }

    pub fn options(mut self, items: impl IntoIterator<Item = FieldOption>) -> Self {
        self.editable_options = Some(items.into_iter().map(FieldOption::to_value).collect());
        self
    }

    pub fn step(mut self, step: f64) -> Self {
        let num = if step.fract() == 0.0 {
            Value::Number((step as i64).into())
        } else {
            Number::from_f64(step)
                .map(Value::Number)
                .unwrap_or(Value::Null)
        };
        self.editable_input.insert("step".into(), num);
        self
    }

    pub fn rules(mut self, rules: impl IntoRuleStrings) -> Self {
        let parsed = rules.into_rule_strings(&self.name);
        append_rules(&mut self.editable_rules, parsed);
        self
    }

    pub fn on_save(
        mut self,
        f: impl Fn(Value, Value) -> Option<Effects> + Send + Sync + 'static,
    ) -> Self {
        let f = Arc::new(f);
        self.on_save_fn = Some(Arc::new(move |id, val| {
            let f = Arc::clone(&f);
            Box::pin(async move { Ok(f(id, val)) })
        }));
        self
    }

    pub fn on_save_async<Fut>(
        mut self,
        f: impl Fn(Value, Value) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: std::future::Future<Output = Result<Option<Effects>, String>> + Send + 'static,
    {
        let f = Arc::new(f);
        self.on_save_fn = Some(Arc::new(move |id, val| {
            let f = Arc::clone(&f);
            Box::pin(async move { f(id, val).await })
        }));
        self
    }

    /// Column width as a CSS length (e.g. `"120px"`, `"10%"`).
    pub fn width(mut self, width: impl Into<String>) -> Self {
        self.width = Some(width.into());
        self
    }

    /// Renders a copy-to-clipboard button next to the cell value.
    pub fn copyable(mut self, message: Option<String>) -> Self {
        self.copyable = Some((message.unwrap_or_else(|| "Copied".into()), 2000));
        self
    }

    /// Renders a copy-to-clipboard button with custom toast message and duration (ms).
    pub fn copyable_with(mut self, message: impl Into<String>, duration_ms: u64) -> Self {
        self.copyable = Some((message.into(), duration_ms));
        self
    }

    pub fn link(
        mut self,
        f: impl Fn(&Map<String, Value>) -> Value + Send + Sync + 'static,
        external: bool,
        icon: Option<&str>,
    ) -> Self {
        self.kind = Some("link".into());
        let mut l = Map::new();
        if external {
            l.insert("external".into(), Value::Bool(true));
        }
        if let Some(ic) = icon {
            l.insert("icon".into(), Value::String(ic.into()));
        }
        self.link_opts = Some(l);
        self.link_fn = Some(Arc::new(f));
        self
    }

    pub fn group(mut self, columns: impl IntoIterator<Item = Column>) -> Self {
        self.kind = Some("group".into());
        self.group_columns = columns.into_iter().collect();
        self
    }

    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("name".into(), Value::String(self.name.clone()));
        if let Some(ref l) = self.label {
            m.insert("label".into(), Value::String(l.clone()));
        }
        if let Some(ref k) = self.kind {
            m.insert("kind".into(), Value::String(k.clone()));
        }
        if self.sortable {
            m.insert("sortable".into(), Value::Bool(true));
        }
        if self.column_searchable {
            m.insert("columnSearchable".into(), Value::Bool(true));
        }
        if self.sticky {
            m.insert("sticky".into(), Value::Bool(true));
        }
        if self.no_wrap {
            m.insert("noWrap".into(), Value::Bool(true));
        }
        if self.emphasized {
            m.insert("emphasized".into(), Value::Bool(true));
        }
        if self.muted {
            m.insert("muted".into(), Value::Bool(true));
        }
        if let Some(ref d) = self.description {
            m.insert("description".into(), Value::String(d.clone()));
        }
        if let Some(ref fmt) = self.format {
            m.insert("format".into(), Value::String(fmt.clone()));
        }
        if let Some(ref sh) = self.shape {
            m.insert("shape".into(), Value::String(sh.clone()));
        }
        if let Some(ref alt) = self.alt {
            m.insert("alt".into(), Value::String(alt.clone()));
        }
        if let Some(lc) = self.line_clamp {
            m.insert("lineClamp".into(), Value::Number(lc.into()));
        }
        if let Some(ref w) = self.width {
            m.insert("width".into(), Value::String(w.clone()));
        }
        if let Some((ref msg, dur)) = self.copyable {
            let mut cp = Map::new();
            cp.insert("message".into(), Value::String(msg.clone()));
            cp.insert("duration".into(), Value::Number(dur.into()));
            m.insert("copyable".into(), Value::Object(cp));
        }
        if let Some(ref exp) = self.export_opts {
            m.insert("export".into(), Value::Object(exp.clone()));
        }
        if let Some(ref cur) = self.currency {
            m.insert("currency".into(), Value::String(cur.clone()));
        }
        if !self.summaries.is_empty() {
            m.insert(
                "summaries".into(),
                Value::Array(self.summaries.iter().map(Summary::to_value).collect()),
            );
        }
        if let Some(ref b) = self.badge_opts {
            m.insert("badge".into(), Value::Object(b.clone()));
        }
        if let Some(ref p) = self.prefix {
            m.insert("prefix".into(), p.clone());
        }
        if let Some(ref s) = self.suffix {
            m.insert("suffix".into(), s.clone());
        }
        if let Some(ref as_kind) = self.editable_as {
            let mut ed = Map::new();
            ed.insert("as".into(), Value::String(as_kind.clone()));
            let constraints = to_constraints(&self.editable_rules);
            if !constraints.is_empty() {
                ed.insert("constraints".into(), Value::Object(constraints));
            }
            if let Some(ref opts) = self.editable_options {
                ed.insert("options".into(), Value::Array(opts.clone()));
            }
            if !self.editable_input.is_empty() {
                ed.insert("input".into(), Value::Object(self.editable_input.clone()));
            }
            m.insert("editable".into(), Value::Object(ed));
        }
        if let Some(ref l) = self.link_opts {
            m.insert("link".into(), Value::Object(l.clone()));
        }
        if !self.group_columns.is_empty() {
            m.insert(
                "columns".into(),
                Value::Array(self.group_columns.iter().map(Column::to_value).collect()),
            );
        }
        Value::Object(m)
    }
}

/// Filter tab on a [`TableBuilder`].
#[derive(Clone)]
pub struct Tab {
    pub name: String,
    pub label: Option<String>,
    pub show_count: bool,
    pub icon: Option<(String, String)>,
    pub tooltip: Option<String>,
    pub description: Option<String>,
    pub filter_field: Option<(String, Value)>,
}

impl std::fmt::Debug for Tab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tab").field("name", &self.name).finish()
    }
}

impl Tab {
    pub fn make(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: None,
            show_count: false,
            icon: None,
            tooltip: None,
            description: None,
            filter_field: None,
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some((name.into(), "left".into()));
        self
    }

    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    pub fn description(mut self, desc: impl Into<String>) -> Self {
        self.description = Some(desc.into());
        self
    }

    pub fn count(mut self) -> Self {
        self.show_count = true;
        self
    }

    /// Declares a simple equality filter (`WHERE field = value`) applied when this tab is active.
    pub fn where_eq(mut self, field: impl Into<String>, value: impl Into<Value>) -> Self {
        self.filter_field = Some((field.into(), value.into()));
        self
    }

    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("name".into(), Value::String(self.name.clone()));
        m.insert(
            "label".into(),
            Value::String(self.label.clone().unwrap_or_else(|| self.name.clone())),
        );
        m.insert("count".into(), Value::Bool(self.show_count));
        if let Some((ref ic, ref pos)) = self.icon {
            m.insert("icon".into(), icon_value(ic.clone(), pos));
        }
        if let Some(ref tt) = self.tooltip {
            m.insert("tooltip".into(), Value::String(tt.clone()));
        }
        if let Some(ref desc) = self.description {
            m.insert("description".into(), Value::String(desc.clone()));
        }
        Value::Object(m)
    }
}

/// Fluent builder for a `table` node.
#[derive(Clone)]
pub struct TableBuilder {
    pub name: String,
    pub columns: Vec<Column>,
    pub searchable_fields: Vec<String>,
    pub filters: Vec<FieldBuilder>,
    pub tabs: Vec<Tab>,
    pub header_actions: Vec<ActionBuilder>,
    pub row_actions: Vec<ActionBuilder>,
    pub bulk_actions: Vec<ActionBuilder>,
    pub record_url_fn: Option<RowFn>,
    pub reorder_column: Option<String>,
    pub table_source: Option<String>,
    opts: Map<String, Value>,
    pagination_per_page: u64,
    pagination_options: Vec<u64>,
    pagination_simple: bool,
    filters_in: Option<String>,
    included: bool,
    pub(crate) registry: Option<Registry>,
    pub(crate) ctx: Option<RenderContext>,
}

impl std::fmt::Debug for TableBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TableBuilder")
            .field("name", &self.name)
            .field("columns", &self.columns.len())
            .finish()
    }
}

impl TableBuilder {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            columns: Vec::new(),
            searchable_fields: Vec::new(),
            filters: Vec::new(),
            tabs: Vec::new(),
            header_actions: Vec::new(),
            row_actions: Vec::new(),
            bulk_actions: Vec::new(),
            record_url_fn: None,
            reorder_column: None,
            table_source: None,
            opts: Map::new(),
            pagination_per_page: 25,
            pagination_options: vec![10, 25, 50, 100],
            pagination_simple: false,
            filters_in: None,
            included: true,
            registry: None,
            ctx: None,
        }
    }

    /// Names the backing table/collection passed to `QueryDriver` (defaults to the table's name).
    pub fn source(mut self, source: impl Into<String>) -> Self {
        self.table_source = Some(source.into());
        self
    }

    pub fn columns(mut self, cols: impl IntoIterator<Item = Column>) -> Self {
        self.columns = cols.into_iter().collect();
        self
    }

    pub fn searchable(mut self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let list: Vec<String> = fields.into_iter().map(Into::into).collect();
        self.opts.insert(
            "searchable".into(),
            Value::Array(list.iter().cloned().map(Value::String).collect()),
        );
        self.searchable_fields = list;
        self
    }

    pub fn filters(mut self, filters: impl IntoIterator<Item = impl Into<FieldBuilder>>) -> Self {
        self.filters = filters.into_iter().map(Into::into).collect();
        self
    }

    pub fn defer_filters(mut self) -> Self {
        self.opts.insert("deferFilters".into(), Value::Bool(true));
        self
    }

    pub fn poll(mut self, seconds: u64) -> Self {
        assert!(seconds >= 5, "poll interval must be at least 5 seconds");
        self.opts
            .insert("poll".into(), Value::Number(seconds.into()));
        self
    }

    pub fn filters_in(mut self, mode: &str) -> Self {
        self.filters_in = Some(mode.into());
        self
    }

    pub fn filters_form_columns(mut self, cols: u64) -> Self {
        self.opts
            .insert("filtersFormColumns".into(), Value::Number(cols.into()));
        self
    }

    pub fn search_placeholder(mut self, text: impl Into<String>) -> Self {
        self.opts
            .insert("searchPlaceholder".into(), Value::String(text.into()));
        self
    }

    pub fn column_toggle(mut self, enabled: bool) -> Self {
        self.opts
            .insert("columnToggle".into(), Value::Bool(enabled));
        self
    }

    pub fn empty_state(
        mut self,
        heading: impl Into<String>,
        description: Option<&str>,
        icon: Option<&str>,
    ) -> Self {
        let mut m = Map::new();
        m.insert("heading".into(), Value::String(heading.into()));
        if let Some(d) = description {
            m.insert("description".into(), Value::String(d.into()));
        }
        if let Some(ic) = icon {
            m.insert("icon".into(), Value::String(ic.into()));
        }
        self.opts.insert("emptyState".into(), Value::Object(m));
        self
    }

    pub fn header_actions(mut self, actions: impl IntoIterator<Item = ActionBuilder>) -> Self {
        self.opts
            .insert("headerActions".into(), Value::Array(Vec::new()));
        self.header_actions = actions.into_iter().collect();
        self
    }

    pub fn record_url(
        mut self,
        f: impl Fn(&Map<String, Value>) -> Value + Send + Sync + 'static,
    ) -> Self {
        self.record_url_fn = Some(Arc::new(f));
        self.opts.insert("recordUrl".into(), Value::Bool(true));
        self
    }

    pub fn open_record_url_in_new_tab(mut self) -> Self {
        self.opts
            .insert("recordUrlNewTab".into(), Value::Bool(true));
        self
    }

    pub fn default_sort(mut self, field: impl Into<String>, dir: impl Into<String>) -> Self {
        let mut s = Map::new();
        s.insert("field".into(), Value::String(field.into()));
        s.insert("dir".into(), Value::String(dir.into()));
        self.opts.insert("defaultSort".into(), Value::Object(s));
        self
    }

    pub fn reorderable(mut self, column: impl Into<String>) -> Self {
        let col = column.into();
        let mut r = Map::new();
        r.insert("column".into(), Value::String(col.clone()));
        self.opts.insert("reorder".into(), Value::Object(r));
        self.reorder_column = Some(col);
        self
    }

    pub fn groups(mut self, column: impl Into<String>, collapsible: bool, collapsed: bool) -> Self {
        let mut g = Map::new();
        g.insert("column".into(), Value::String(column.into()));
        g.insert("collapsible".into(), Value::Bool(collapsible));
        g.insert("collapsed".into(), Value::Bool(collapsed));
        self.opts.insert("groups".into(), Value::Object(g));
        self
    }

    pub fn tabs(mut self, tabs: impl IntoIterator<Item = Tab>) -> Self {
        self.tabs = tabs.into_iter().collect();
        self
    }

    /// Set the row-click action name (must match an entry in `row_actions`).
    pub fn row_click(mut self, action_name: impl Into<String>) -> Self {
        self.opts
            .insert("rowClick".into(), Value::String(action_name.into()));
        self
    }

    pub fn row_actions(mut self, actions: impl IntoIterator<Item = ActionBuilder>) -> Self {
        self.opts
            .insert("rowActions".into(), Value::Array(Vec::new()));
        self.row_actions = actions.into_iter().collect();
        self
    }

    pub fn bulk_actions(mut self, actions: impl IntoIterator<Item = ActionBuilder>) -> Self {
        self.opts
            .insert("bulkActions".into(), Value::Array(Vec::new()));
        self.bulk_actions = actions.into_iter().collect();
        self
    }

    pub fn per_page(mut self, per_page: u64) -> Self {
        self.pagination_per_page = per_page;
        self
    }

    pub fn simple_pagination(mut self) -> Self {
        self.pagination_simple = true;
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }

    pub fn default_sort_spec(&self) -> Option<(String, String)> {
        let obj = self.opts.get("defaultSort")?.as_object()?;
        Some((
            obj.get("field")?.as_str()?.to_string(),
            obj.get("dir")?.as_str()?.to_string(),
        ))
    }

    pub fn default_per_page(&self) -> u64 {
        self.pagination_per_page
    }
}

impl IntoNode for TableBuilder {
    fn into_node(mut self) -> Node {
        let filter_actions = |actions: Vec<ActionBuilder>,
                              ctx: &Option<RenderContext>,
                              reg: &Option<Registry>|
         -> Vec<ActionBuilder> {
            actions
                .into_iter()
                .filter(|a| {
                    if let (Some((ability, args)), Some(c)) = (&a.ability, ctx) {
                        c.allows(ability, args)
                    } else {
                        true
                    }
                })
                .map(|mut a| {
                    if a.registry.is_none() {
                        a.registry = reg.clone();
                    }
                    if a.ctx.is_none() {
                        a.ctx = ctx.clone();
                    }
                    a
                })
                .collect()
        };

        self.header_actions = filter_actions(self.header_actions, &self.ctx, &self.registry);
        self.row_actions = filter_actions(self.row_actions, &self.ctx, &self.registry);
        self.bulk_actions = filter_actions(self.bulk_actions, &self.ctx, &self.registry);

        if self.included
            && let Some(ref reg) = self.registry
        {
            for f in &self.filters {
                reg.fields
                    .write()
                    .expect("fields lock")
                    .insert(f.name.clone(), f.clone());
            }
            for a in self
                .header_actions
                .iter()
                .chain(self.row_actions.iter())
                .chain(self.bulk_actions.iter())
            {
                reg.actions
                    .write()
                    .expect("actions lock")
                    .insert(a.name.clone(), a.clone());
            }
            reg.tables
                .write()
                .expect("tables lock")
                .insert(self.name.clone(), self.clone());
        }

        let mut opts = self.opts;
        if opts.contains_key("headerActions") {
            let arr = collect_children(self.header_actions);
            if arr.is_empty() {
                opts.shift_remove("headerActions");
            } else {
                opts.insert("headerActions".into(), Value::Array(arr));
            }
        }
        if opts.contains_key("rowActions") {
            let arr = collect_children(self.row_actions);
            if arr.is_empty() {
                opts.shift_remove("rowActions");
            } else {
                opts.insert("rowActions".into(), Value::Array(arr));
            }
        }
        if opts.contains_key("bulkActions") {
            let arr = collect_children(self.bulk_actions);
            if arr.is_empty() {
                opts.shift_remove("bulkActions");
            } else {
                opts.insert("bulkActions".into(), Value::Array(arr));
            }
        }
        if !self.filters.is_empty() {
            opts.insert(
                "filters".into(),
                Value::Array(collect_children(self.filters)),
            );
        }
        if let Some(mode) = self.filters_in {
            opts.insert("filtersIn".into(), Value::String(mode));
        }
        if !self.tabs.is_empty() {
            opts.insert(
                "tabs".into(),
                Value::Array(self.tabs.iter().map(Tab::to_value).collect()),
            );
        }
        let mut pagination = Map::new();
        pagination.insert(
            "perPage".into(),
            Value::Number(self.pagination_per_page.into()),
        );
        pagination.insert(
            "options".into(),
            Value::Array(
                self.pagination_options
                    .into_iter()
                    .map(|n| Value::Number(n.into()))
                    .collect(),
            ),
        );
        if self.pagination_simple {
            pagination.insert("simple".into(), Value::Bool(true));
        }
        opts.insert("pagination".into(), Value::Object(pagination));
        opts.insert("name".into(), Value::String(self.name.clone()));
        opts.insert(
            "columns".into(),
            Value::Array(self.columns.iter().map(Column::to_value).collect()),
        );
        Node::with_parts("table", opts, Some(self.name), Map::new()).when(self.included)
    }
}
