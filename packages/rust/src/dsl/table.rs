//! Tables (`table` nodes): columns, summaries, filter tabs, actions, and pagination.

use std::future::Future;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::AdminError;

use super::action::ActionBuilder;
use super::blocks::{BadgeSpec, TextBlock};
use super::callback::{Callback, from_async, from_sync};
use super::context::RenderContext;
use super::effects::Effects;
use super::enums::{FiltersLayout, SortDir};
use super::fields::{FieldBuilder, FieldOption, num_value};
use super::node::{Embedded, Icon, IconPosition, IntoNode, Node, serialize_detached};
use super::rules::{IntoRules, Rule, append_rules, to_constraints};
use super::walk::Interactive;

/// Per-row value computed while rows are projected (record URLs, links). Synchronous:
/// it runs for every row of every page.
pub type RowFn = Arc<dyn Fn(&Map<String, Value>) -> Value + Send + Sync>;
/// Inline cell save: `(row id, new value)` -> optional effects.
pub type InlineSaveFn = Callback<(Value, Value), Option<Effects>>;
/// Custom summary over the current page's rows. Synchronous: it runs on loaded rows.
pub type SummaryCustomFn = Arc<dyn Fn(&[Map<String, Value>]) -> Value + Send + Sync>;

/// Aggregate a column summary computes (`structure.schema.json` `summaries[].type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SummaryKind {
    /// Sum of the column.
    Sum,
    /// Average of the column.
    Avg,
    /// Smallest value.
    Min,
    /// Largest value.
    Max,
    /// Row count.
    Count,
    /// Computed by [`Summary::using`].
    Custom,
}

impl SummaryKind {
    /// The wire spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Avg => "avg",
            Self::Min => "min",
            Self::Max => "max",
            Self::Count => "count",
            Self::Custom => "custom",
        }
    }
}

/// Column summary definition (`Summary::sum`, `avg`, `min`, `max`, `count`, `using`).
#[must_use]
#[derive(Clone, Serialize)]
pub struct Summary {
    /// The aggregate.
    #[serde(rename = "type")]
    pub kind: SummaryKind,
    /// Label shown before the value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Custom computation (`SummaryKind::Custom`).
    #[serde(skip)]
    pub custom_fn: Option<SummaryCustomFn>,
}

impl std::fmt::Debug for Summary {
    // `custom_fn` is a closure.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Summary")
            .field("kind", &self.kind)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl Summary {
    const fn of(kind: SummaryKind) -> Self {
        Self {
            kind,
            label: None,
            custom_fn: None,
        }
    }

    /// Sum of the column.
    pub const fn sum() -> Self {
        Self::of(SummaryKind::Sum)
    }

    /// Average of the column.
    pub const fn avg() -> Self {
        Self::of(SummaryKind::Avg)
    }

    /// Smallest value.
    pub const fn min() -> Self {
        Self::of(SummaryKind::Min)
    }

    /// Largest value.
    pub const fn max() -> Self {
        Self::of(SummaryKind::Max)
    }

    /// Row count.
    pub const fn count() -> Self {
        Self::of(SummaryKind::Count)
    }

    /// Custom computation over the page's rows.
    pub fn using(f: impl Fn(&[Map<String, Value>]) -> Value + Send + Sync + 'static) -> Self {
        Self {
            custom_fn: Some(Arc::new(f)),
            ..Self::of(SummaryKind::Custom)
        }
    }

    /// Label shown before the value.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Serializes the summary into its wire object.
    #[must_use]
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("Summary serialization is infallible")
    }
}

/// Fluent builder for a table column.
#[must_use]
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
    pub editable_rules: Vec<Rule>,
    pub editable_options: Option<Vec<Value>>,
    pub editable_input: Map<String, Value>,
    pub on_save_fn: Option<InlineSaveFn>,
    pub link_opts: Option<Map<String, Value>>,
    pub link_fn: Option<RowFn>,
    pub group_columns: Vec<Column>,
}

impl std::fmt::Debug for Column {
    // `on_save_fn` and `link_fn` are closures; show the wire-facing state.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Column")
            .field("name", &self.name)
            .field("label", &self.label)
            .field("kind", &self.kind)
            .field("summaries", &self.summaries)
            .field("editable_as", &self.editable_as)
            .field("editable_rules", &self.editable_rules)
            .finish_non_exhaustive()
    }
}

impl Column {
    /// A column reading the row attribute `name`.
    pub fn new(name: impl Into<String>) -> Self {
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
        Self::new(name).label(label).kind("text")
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
        self.editable_options = Some(items.into_iter().map(|o| o.to_value()).collect());
        self
    }

    /// Step of an inline number input.
    pub fn step(mut self, step: f64) -> Self {
        self.editable_input.insert("step".into(), num_value(step));
        self
    }

    pub fn rules(mut self, rules: impl IntoRules) -> Self {
        let parsed = rules.into_rules(&self.name);
        append_rules(&mut self.editable_rules, parsed);
        self
    }

    /// Synchronous inline-save hook: `(row id, new value)` -> optional effects.
    pub fn on_save(
        mut self,
        f: impl Fn(Value, Value) -> Option<Effects> + Send + Sync + 'static,
    ) -> Self {
        self.on_save_fn = Some(from_sync(move |(id, val)| f(id, val)));
        self
    }

    /// Async inline-save hook.
    pub fn on_save_async<Fut>(
        mut self,
        f: impl Fn(Value, Value) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<Option<Effects>, AdminError>> + Send + 'static,
    {
        self.on_save_fn = Some(from_async(move |(id, val)| f(id, val)));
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
                serde_json::to_value(&self.summaries).expect("Summary serialization is infallible"),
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
#[must_use]
#[derive(Debug, Clone)]
pub struct Tab {
    pub name: String,
    pub label: Option<String>,
    pub show_count: bool,
    pub icon: Option<Icon>,
    pub tooltip: Option<String>,
    pub description: Option<String>,
    pub filter_field: Option<(String, Value)>,
}

impl Tab {
    /// A filter tab named `name`.
    pub fn new(name: impl Into<String>) -> Self {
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
        self.icon = Some(Icon::new(name, IconPosition::Left));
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
        if let Some(ref icon) = self.icon {
            m.insert("icon".into(), icon.to_value());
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
#[must_use]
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
    filters_in: Option<FiltersLayout>,
    included: bool,
    pub(crate) ctx: Option<RenderContext>,
}

impl std::fmt::Debug for TableBuilder {
    // `record_url_fn` is a closure; show the wire-facing state.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TableBuilder")
            .field("name", &self.name)
            .field("columns", &self.columns)
            .field("filters", &self.filters)
            .field("tabs", &self.tabs)
            .field("opts", &self.opts)
            .field("included", &self.included)
            .finish_non_exhaustive()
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

    /// Where the filters render.
    pub fn filters_in(mut self, layout: FiltersLayout) -> Self {
        self.filters_in = Some(layout);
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

    /// Sort applied when the request names none.
    pub fn default_sort(mut self, field: impl Into<String>, dir: SortDir) -> Self {
        let mut s = Map::new();
        s.insert("field".into(), Value::String(field.into()));
        s.insert("dir".into(), dir.as_str().into());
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

    /// The [`TableBuilder::default_sort`] field and direction.
    #[must_use]
    pub fn default_sort_spec(&self) -> Option<(String, SortDir)> {
        let obj = self.opts.get("defaultSort")?.as_object()?;
        let field = obj.get("field")?.as_str()?.to_string();
        let dir = serde_json::from_value(obj.get("dir")?.clone()).ok()?;
        Some((field, dir))
    }

    pub fn default_per_page(&self) -> u64 {
        self.pagination_per_page
    }
}

impl IntoNode for TableBuilder {
    fn into_node(mut self) -> Node {
        // The snapshot keeps its actions: the export endpoint reads them back from the registry.
        let snapshot = Interactive::Table(Box::new(self.clone()));
        let ctx = self.ctx.clone();
        let inherit = |actions: Vec<ActionBuilder>| -> Vec<Node> {
            actions
                .into_iter()
                .map(|a| a.inherit_ctx(ctx.as_ref()).into_node())
                .collect()
        };
        let header = inherit(std::mem::take(&mut self.header_actions));
        let row = inherit(std::mem::take(&mut self.row_actions));
        let bulk = inherit(std::mem::take(&mut self.bulk_actions));

        let mut embedded = Embedded::default();
        let mut opts = self.opts;
        for (key, nodes) in [
            ("headerActions", header),
            ("rowActions", row),
            ("bulkActions", bulk),
        ] {
            if !opts.contains_key(key) {
                continue;
            }
            let list = embedded.values(nodes);
            if list.is_empty() {
                opts.shift_remove(key);
            } else {
                opts.insert(key.into(), Value::Array(list));
            }
        }
        if !self.filters.is_empty() {
            opts.insert(
                "filters".into(),
                Value::Array(serialize_detached(self.filters)),
            );
        }
        if let Some(layout) = self.filters_in {
            opts.insert("filtersIn".into(), layout.as_str().into());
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
        Node::with_parts("table", opts, Some(self.name), Map::new())
            .when(self.included)
            .with_interactive(snapshot)
            .with_embedded(embedded)
    }
}
