//! Table columns: display formatting, server-side projection hooks, inline editing, export
//! and search options. Mirrors PHP's `Dsl/Column.php`, wire key order included.

use std::future::Future;
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::error::AdminError;

use crate::dsl::blocks::{BadgeSpec, IconMapSpec, TextBlock};
use crate::dsl::callback::{Callback, CallbackData, decoding, field_error};
use crate::dsl::context::AuthUser;
use crate::dsl::effects::Effects;
use crate::dsl::enums::{Breakpoint, ColumnAlign};
use crate::dsl::fields::{FieldOption, num_value};
use crate::dsl::node::{Icon, IconPosition, IntoNode};
use crate::dsl::rules::{IntoRules, Rule, append_rules, to_constraints};

use super::{Summary, SummaryKind};
use crate::server::RelatedField;

/// A table row as the driver returns it.
pub type Row = Map<String, Value>;
/// Per-row value computed while rows are projected (record URLs, links). Synchronous:
/// it runs for every row of every page.
pub type RowFn = Arc<dyn Fn(&Row) -> Value + Send + Sync>;
/// Per-row text (tooltip, description); `None` or `""` leaves the row without one.
pub type RowTextFn = Arc<dyn Fn(&Row) -> Option<String> + Send + Sync>;
/// A cell formatter over the stored value and its row ([`Column::format_using`]).
pub type FormatFn = Arc<dyn Fn(&Value, &Row) -> Value + Send + Sync>;
/// Inline cell save: the stored edit -> optional effects.
pub type InlineSaveFn = Callback<InlineSaveCtx, Option<Effects>>;

/// Payload passed to [`Column::on_save`]: the edited row's key and the validated value,
/// deserialized into `V` (the raw JSON by default).
#[derive(Debug, Clone)]
pub struct InlineSaveCtx<V = Value> {
    /// The edited row's key.
    pub id: Value,
    /// The edited column.
    pub column: String,
    /// The stored value.
    pub value: V,
    /// The signed-in user.
    pub user: Option<AuthUser>,
}

/// Whether a validated edit of `column` fits the inline-save hook's value type.
pub(crate) type InlineSaveCheck = fn(column: &str, value: &Value) -> Result<(), AdminError>;

impl InlineSaveCtx {
    fn check<V: DeserializeOwned>(column: &str, value: &Value) -> Result<(), AdminError> {
        V::deserialize(value)
            .map(drop)
            .map_err(|err| field_error(column.to_string(), &err))
    }

    fn decode<V: DeserializeOwned>(self) -> Result<InlineSaveCtx<V>, AdminError> {
        let value = serde_json::from_value(self.value)
            .map_err(|err| field_error(self.column.clone(), &err))?;
        Ok(InlineSaveCtx {
            id: self.id,
            column: self.column,
            value,
            user: self.user,
        })
    }
}

/// Icons and colors of a `boolean` column ([`Column::boolean_with`]).
#[must_use]
#[derive(Debug, Clone, Default)]
pub struct BooleanDisplay {
    true_icon: Option<String>,
    false_icon: Option<String>,
    true_color: Option<String>,
    false_color: Option<String>,
}

impl BooleanDisplay {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn true_icon(mut self, icon: impl Into<String>) -> Self {
        self.true_icon = Some(icon.into());
        self
    }

    pub fn false_icon(mut self, icon: impl Into<String>) -> Self {
        self.false_icon = Some(icon.into());
        self
    }

    pub fn true_color(mut self, color: impl Into<String>) -> Self {
        self.true_color = Some(color.into());
        self
    }

    pub fn false_color(mut self, color: impl Into<String>) -> Self {
        self.false_color = Some(color.into());
        self
    }

    fn to_map(&self) -> Map<String, Value> {
        [
            ("trueIcon", &self.true_icon),
            ("falseIcon", &self.false_icon),
            ("trueColor", &self.true_color),
            ("falseColor", &self.false_color),
        ]
        .into_iter()
        .filter_map(|(k, v)| v.clone().map(|v| (k.to_string(), Value::String(v))))
        .collect()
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
    pub line_clamp: Option<u32>,
    pub width: Option<String>,
    pub copyable: Option<(String, u64)>,
    pub export_opts: Option<Map<String, Value>>,
    pub summaries: Vec<Summary>,
    pub editable_as: Option<String>,
    pub editable_rules: Vec<Rule>,
    pub editable_options: Option<Vec<Value>>,
    pub editable_input: Map<String, Value>,
    pub on_save_fn: Option<InlineSaveFn>,
    /// Checks an edit fits the hook's value type before the driver stores it.
    pub(crate) on_save_check: Option<InlineSaveCheck>,
    pub link_fn: Option<RowFn>,
    pub group_columns: Vec<Column>,
    pub(crate) searchable: bool,
    pub(crate) sort_by: Option<String>,
    pub(crate) toggleable: bool,
    pub(crate) hidden_by_default: bool,
    pub(crate) visible_from: Option<Breakpoint>,
    pub(crate) visible: bool,
    pub(crate) align: Option<ColumnAlign>,
    pub(crate) icon: Option<Icon>,
    pub(crate) wrap: Option<bool>,
    pub(crate) tooltip: Option<String>,
    pub(crate) tooltip_fn: Option<RowTextFn>,
    pub(crate) description_fn: Option<RowTextFn>,
    pub(crate) uppercase: bool,
    pub(crate) translatable: bool,
    pub(crate) format_fn: Option<FormatFn>,
    pub(crate) export_fn: Option<FormatFn>,
    /// Kind metadata (`format`, `decimals`, `currency`, `badge`, `boolean`, `iconMap`,
    /// `shape`, `alt`, `link`), in the order it was set, as PHP's `kindMeta`.
    pub(crate) kind_meta: Map<String, Value>,
    /// `prefix` / `suffix` display nodes, in the order they were set.
    pub(crate) affixes: Map<String, Value>,
    /// Extra row fields this column's closures read ([`Column::uses`]).
    pub(crate) uses: Vec<String>,
    /// The related value the column shows ([`Column::related`]); such a column is read-only.
    pub(crate) related: Option<RelatedField>,
}

impl std::fmt::Debug for Column {
    // The hooks are closures; show the wire-facing state.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Column")
            .field("name", &self.name)
            .field("label", &self.label)
            .field("kind", &self.kind)
            .field("kind_meta", &self.kind_meta)
            .field("visible", &self.visible)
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
            line_clamp: None,
            width: None,
            copyable: None,
            export_opts: None,
            summaries: Vec::new(),
            editable_as: None,
            editable_rules: Vec::new(),
            editable_options: None,
            editable_input: Map::new(),
            on_save_fn: None,
            on_save_check: None,
            link_fn: None,
            group_columns: Vec::new(),
            searchable: false,
            sort_by: None,
            toggleable: false,
            hidden_by_default: false,
            visible_from: None,
            visible: true,
            align: None,
            icon: None,
            wrap: None,
            tooltip: None,
            tooltip_fn: None,
            description_fn: None,
            uppercase: false,
            translatable: false,
            format_fn: None,
            export_fn: None,
            kind_meta: Map::new(),
            affixes: Map::new(),
            uses: Vec::new(),
            related: None,
        }
    }

    /// Shorthand for a plain text column `{ name: label }`.
    pub fn text(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(name).label(label).kind("text")
    }

    /// Column header text; the client humanizes `name` when unset.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Raw kind string; prefer a dedicated kind method when one exists.
    pub fn kind(mut self, kind: impl Into<String>) -> Self {
        self.kind = Some(kind.into());
        self
    }

    /// Lets the user sort the table by this column.
    pub fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }

    /// Server-only: sorting this column orders the query by `field` instead of its name.
    /// Never serialized.
    pub fn sort_by(mut self, field: impl Into<String>) -> Self {
        self.sort_by = Some(field.into());
        self
    }

    /// Includes this column in the table-wide search (a group: all its children).
    pub fn searchable(mut self) -> Self {
        self.searchable = true;
        self
    }

    /// A per-column search input in the table header.
    pub fn individually_searchable(mut self) -> Self {
        self.column_searchable = true;
        self
    }

    /// Lets the user show/hide the column in the column-visibility menu.
    pub fn toggleable(mut self) -> Self {
        self.toggleable = true;
        self
    }

    /// [`toggleable`](Self::toggleable), starting hidden; the column still ships.
    pub fn hidden_by_default(mut self) -> Self {
        self.toggleable = true;
        self.hidden_by_default = true;
        self
    }

    /// Hides the column by default while the table is narrower than `breakpoint`, measured on
    /// the table's own width (sm 24rem, md 28rem, lg 32rem, xl 36rem). Only the default: the
    /// user can still turn it on from the column menu, and that choice wins at every width.
    pub fn visible_from(mut self, breakpoint: Breakpoint) -> Self {
        self.visible_from = Some(breakpoint);
        self
    }

    /// Leaves the column out of the wire, the rows, search, export and inline edits: no
    /// client can bring it back.
    pub fn hidden(mut self) -> Self {
        self.visible = false;
        self
    }

    /// Server-side visibility gate, decided per request (e.g. by the user's role): `false`
    /// behaves as [`hidden`](Self::hidden).
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Horizontal alignment of the cell and its header.
    pub fn align(mut self, align: ColumnAlign) -> Self {
        self.align = Some(align);
        self
    }

    /// A fixed icon before every cell value (kebab-case Lucide name).
    pub fn icon(self, name: impl Into<String>) -> Self {
        self.icon_pos(name, IconPosition::Left)
    }

    /// A fixed icon beside every cell value, at `position`.
    pub fn icon_pos(mut self, name: impl Into<String>, position: IconPosition) -> Self {
        self.icon = Some(Icon::new(name, position));
        self
    }

    /// Column width as a CSS length (e.g. `"120px"`, `"10%"`).
    pub fn width(mut self, width: impl Into<String>) -> Self {
        self.width = Some(width.into());
        self
    }

    /// Pins the column to the left edge while the table scrolls horizontally.
    pub fn sticky(mut self) -> Self {
        self.sticky = true;
        self
    }

    /// Lets the cell wrap. Exclusive with truncate/no_wrap/line_clamp: the last call wins.
    pub fn wrap(mut self) -> Self {
        self.set_line_mode(Some(true), false, None);
        self
    }

    /// Truncates the cell with an ellipsis. The last line-mode call wins.
    pub fn truncate(mut self) -> Self {
        self.set_line_mode(Some(false), false, None);
        self
    }

    /// Keeps the cell on one line. The last line-mode call wins.
    pub fn no_wrap(mut self) -> Self {
        self.set_line_mode(None, true, None);
        self
    }

    /// At most `lines` lines, the last one ending in an ellipsis. The last line-mode call
    /// wins.
    ///
    /// # Panics
    /// When `lines` is `0`.
    pub fn line_clamp(mut self, lines: u32) -> Self {
        assert!(
            lines >= 1,
            "Column [{}]: line_clamp() needs at least 1 line",
            self.name
        );
        self.set_line_mode(None, false, Some(lines));
        self
    }

    fn set_line_mode(&mut self, wrap: Option<bool>, no_wrap: bool, line_clamp: Option<u32>) {
        self.wrap = wrap;
        self.no_wrap = no_wrap;
        self.line_clamp = line_clamp;
    }

    /// A static tooltip on every cell.
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// A per-row tooltip, resolved on the server into the row's `_tooltips`.
    pub fn tooltip_using(
        mut self,
        f: impl Fn(&Row) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        self.tooltip_fn = Some(Arc::new(f));
        self
    }

    /// A static muted line under every cell.
    pub fn description(mut self, desc: impl Into<String>) -> Self {
        self.description = Some(desc.into());
        self
    }

    /// A per-row muted line under the cell, resolved on the server into `_descriptions`.
    pub fn description_using(
        mut self,
        f: impl Fn(&Row) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        self.description_fn = Some(Arc::new(f));
        self
    }

    /// The cell shows the stored locale map's value in the default content locale (else
    /// the first filled one), as PHP's `TranslatableValue::pick`.
    pub fn translatable(mut self) -> Self {
        self.translatable = true;
        self
    }

    /// Emphasized primary label style.
    pub fn emphasized(mut self) -> Self {
        self.emphasized = true;
        self
    }

    /// Small muted style for secondary metadata.
    pub fn muted(mut self) -> Self {
        self.muted = true;
        self
    }

    /// Uppercase with wide tracking, for short code-like values.
    pub fn uppercase(mut self) -> Self {
        self.uppercase = true;
        self
    }

    /// Server-side formatter over the stored value and its row; runs instead of the kind's
    /// own formatting (dates, numbers, money). Not run for inline-editable columns, whose
    /// editor needs the stored value: decorate those with `prefix` / `suffix`.
    pub fn format_using(
        mut self,
        f: impl Fn(&Value, &Row) -> Value + Send + Sync + 'static,
    ) -> Self {
        self.format_fn = Some(Arc::new(f));
        self
    }

    /// Row fields this column's closures (link, `format_using`, tooltip, description,
    /// `export_using`) read besides the column itself, so the driver selects them.
    pub fn uses(mut self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.uses.extend(fields.into_iter().map(Into::into));
        self
    }

    /// How the column lands in an export file: `label` renames its header, `enabled: false`
    /// leaves it unticked in the export dialog.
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

    /// The exported value, from the stored value and its row, instead of the cell's.
    pub fn export_using(
        mut self,
        f: impl Fn(&Value, &Row) -> Value + Send + Sync + 'static,
    ) -> Self {
        self.export_opts.get_or_insert_with(Map::new);
        self.export_fn = Some(Arc::new(f));
        self
    }

    /// Summaries under the column, in the footer and at the end of each row group.
    ///
    /// # Panics
    /// When a [`related`](Self::related) column asks for `sum`/`avg`/`min`/`max`: those
    /// aggregate a column of the table's own source; use [`Summary::using`] instead.
    pub fn summarize(mut self, summaries: impl IntoIterator<Item = Summary>) -> Self {
        self.summaries = summaries.into_iter().collect();
        let aggregated = self
            .summaries
            .iter()
            .find(|s| !matches!(s.kind, SummaryKind::Count | SummaryKind::Custom));
        if let (Some(_), Some(summary)) = (&self.related, aggregated) {
            panic!(
                "Column [{}]: Summary::{}() needs a column of the table's own source — use \
                 Summary::using() for a relation value",
                self.name,
                summary.kind.as_str()
            );
        }
        self
    }

    fn kind_with(mut self, kind: &str, meta: Option<(&str, Value)>) -> Self {
        self.kind = Some(kind.into());
        if let Some((key, value)) = meta {
            self.kind_meta.insert(key.into(), value);
        }
        self
    }

    /// A `date` cell, formatted on the server with a PHP date format (`d.m.Y`).
    pub fn date(self, format: impl Into<String>) -> Self {
        self.kind_with("date", Some(("format", Value::String(format.into()))))
    }

    /// A `datetime` cell, formatted on the server with a PHP date format (`d.m.Y H:i`).
    pub fn datetime(self, format: impl Into<String>) -> Self {
        self.kind_with("datetime", Some(("format", Value::String(format.into()))))
    }

    /// A `time` cell, formatted on the server with a PHP date format (`H:i`).
    pub fn time(self, format: impl Into<String>) -> Self {
        self.kind_with("time", Some(("format", Value::String(format.into()))))
    }

    /// A `number` cell, shown as stored.
    pub fn number(self) -> Self {
        self.kind_with("number", None)
    }

    /// A `number` cell formatted as PHP's `number_format($value, $decimals)`.
    pub fn decimals(self, decimals: u32) -> Self {
        self.kind_with("number", Some(("decimals", Value::from(decimals))))
    }

    /// Minor units (cents) shown as `"123.45 USD"`.
    pub fn money(self, currency: impl Into<String>) -> Self {
        self.kind_with("money", Some(("currency", Value::String(currency.into()))))
    }

    /// A `boolean` icon cell.
    pub fn boolean(self) -> Self {
        self.kind_with("boolean", None)
    }

    /// A `boolean` icon cell with its own icons and colors.
    pub fn boolean_with(self, display: BooleanDisplay) -> Self {
        let meta = display.to_map();
        let meta = (!meta.is_empty()).then(|| ("boolean", Value::Object(meta)));
        self.kind_with("boolean", meta)
    }

    /// A colored badge keyed by the stored value.
    pub fn badge(self, entries: impl IntoIterator<Item = (impl Into<String>, BadgeSpec)>) -> Self {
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
        self.kind_with("badge", Some(("badge", Value::Object(b))))
    }

    /// An icon keyed by the stored value; a value without an entry shows as text.
    pub fn icon_map(
        self,
        entries: impl IntoIterator<Item = (impl Into<String>, IconMapSpec)>,
    ) -> Self {
        let map = entries
            .into_iter()
            .map(|(key, spec)| {
                let mut item = Map::new();
                item.insert("icon".into(), Value::String(spec.icon));
                if let Some(c) = spec.color {
                    item.insert("color".into(), Value::String(c));
                }
                (key.into(), Value::Object(item))
            })
            .collect();
        self.kind_with("icon", Some(("iconMap", Value::Object(map))))
    }

    /// A thumbnail image.
    pub fn image(self) -> Self {
        self.kind_with("image", None)
    }

    /// A color swatch.
    pub fn color(self) -> Self {
        self.kind_with("color", None)
    }

    fn shape(mut self, shape: &str) -> Self {
        self.kind_meta
            .insert("shape".into(), Value::String(shape.into()));
        self
    }

    /// Square image shape. The last shape call wins.
    pub fn square(self) -> Self {
        self.shape("square")
    }

    /// Circular image shape. The last shape call wins.
    pub fn circular(self) -> Self {
        self.shape("circular")
    }

    /// Rounded image shape. The last shape call wins.
    pub fn rounded(self) -> Self {
        self.shape("rounded")
    }

    /// Alt text of the image thumbnail.
    pub fn alt(mut self, alt: impl Into<String>) -> Self {
        self.kind_meta
            .insert("alt".into(), Value::String(alt.into()));
        self
    }

    pub fn prefix(mut self, text: impl Into<String>) -> Self {
        let node = TextBlock::new(text).into_node().to_value();
        self.affixes.insert("prefix".into(), node);
        self
    }

    pub fn suffix(mut self, text: impl Into<String>) -> Self {
        let node = TextBlock::new(text).into_node().to_value();
        self.affixes.insert("suffix".into(), node);
        self
    }

    /// An inline boolean toggle (`kind: boolean`).
    pub fn toggle(mut self) -> Self {
        self.assert_writable("toggle");
        self.kind = Some("boolean".into());
        self.editable_as = Some("boolean".into());
        self
    }

    /// An inline text input (`kind: text` unless a kind is set).
    pub fn text_input(mut self) -> Self {
        self.assert_writable("text_input");
        self.kind.get_or_insert_with(|| "text".into());
        self.editable_as = Some("text".into());
        self
    }

    /// An inline select (`kind: select` unless a kind is set). Its static
    /// [`options`](Self::options) imply a `Rule::In` over their values, unless
    /// [`rules`](Self::rules) declares its own.
    pub fn select_column(mut self) -> Self {
        self.assert_writable("select_column");
        self.kind.get_or_insert_with(|| "select".into());
        self.editable_as = Some("select".into());
        self
    }

    /// An inline number input (`kind: number` unless a kind is set); cells stay raw.
    pub fn number_input(mut self) -> Self {
        self.assert_writable("number_input");
        self.kind.get_or_insert_with(|| "number".into());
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

    /// Inline-save hook, run after the driver stored the edit. The validated value
    /// deserializes into `V` (a mismatch is a `422` on the column); the hook may answer
    /// effects.
    pub fn on_save<V, Fut>(
        mut self,
        f: impl Fn(InlineSaveCtx<V>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        V: CallbackData,
        Fut: Future<Output = Result<Option<Effects>, AdminError>> + Send + 'static,
    {
        self.on_save_fn = Some(decoding(InlineSaveCtx::decode::<V>, f));
        self.on_save_check = Some(InlineSaveCtx::check::<V>);
        self
    }

    /// Renders a copy-to-clipboard button next to the cell value.
    pub fn copyable(mut self, message: Option<String>) -> Self {
        self.copyable = Some((
            message.unwrap_or_else(|| crate::server::translate::text("Copied")),
            2000,
        ));
        self
    }

    /// Renders a copy-to-clipboard button with custom toast message and duration (ms).
    pub fn copyable_with(mut self, message: impl Into<String>, duration_ms: u64) -> Self {
        self.copyable = Some((message.into(), duration_ms));
        self
    }

    /// A link cell: `f` turns the row into the URL, which replaces the cell's value.
    pub fn link(
        mut self,
        f: impl Fn(&Row) -> Value + Send + Sync + 'static,
        external: bool,
        icon: Option<&str>,
    ) -> Self {
        let mut l = Map::new();
        if external {
            l.insert("external".into(), Value::Bool(true));
        }
        if let Some(ic) = icon {
            l.insert("icon".into(), Value::String(ic.into()));
        }
        self.link_fn = Some(Arc::new(f));
        let meta = (!l.is_empty()).then(|| ("link", Value::Object(l)));
        self.kind_with("link", meta)
    }

    /// One header and one stacked cell over several leaf columns.
    pub fn group(mut self, columns: impl IntoIterator<Item = Column>) -> Self {
        self.kind = Some("group".into());
        self.group_columns = columns.into_iter().collect();
        self
    }

    /// Whether the column is inline-editable.
    #[must_use]
    pub fn is_editable(&self) -> bool {
        self.editable_as.is_some()
    }

    /// Whether the server lets the column reach the wire and the rows.
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// The field the query sorts by when this column is sorted.
    #[must_use]
    pub fn sort_field(&self) -> &str {
        self.sort_by.as_deref().unwrap_or(&self.name)
    }

    /// The column's wire object, in PHP's key order.
    #[must_use]
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("name".into(), Value::String(self.name.clone()));
        self.display_wire(&mut m);
        m.extend(self.kind_meta.clone());
        m.extend(self.affixes.clone());
        if !self.group_columns.is_empty() {
            let children = self.group_columns.iter().map(Column::to_value).collect();
            m.insert("columns".into(), Value::Array(children));
        }
        if let Some(ref exp) = self.export_opts {
            m.insert("export".into(), Value::Object(exp.clone()));
        }
        if !self.summaries.is_empty() {
            m.insert(
                "summaries".into(),
                serde_json::to_value(&self.summaries).expect("Summary serialization is infallible"),
            );
        }
        if let Some(editable) = self.editable_wire() {
            m.insert("editable".into(), editable);
        }
        Value::Object(m)
    }

    /// `label` through `copyable`.
    fn display_wire(&self, m: &mut Map<String, Value>) {
        let text = |v: &Option<String>| v.clone().map(Value::String);
        let flag = |on: bool| on.then_some(Value::Bool(true));
        let entries = [
            ("label", text(&self.label)),
            ("kind", text(&self.kind)),
            ("sortable", flag(self.sortable)),
            ("searchable", flag(self.searchable)),
            ("columnSearchable", flag(self.column_searchable)),
            ("toggleable", flag(self.toggleable)),
            ("hiddenByDefault", flag(self.hidden_by_default)),
            (
                "visibleFrom",
                self.visible_from.map(|b| Value::String(b.into())),
            ),
            ("align", self.align.map(|a| Value::String(a.into()))),
            ("icon", self.icon.as_ref().map(Icon::to_value)),
            ("width", text(&self.width)),
            ("sticky", flag(self.sticky)),
            ("wrap", self.wrap.map(Value::Bool)),
            ("noWrap", flag(self.no_wrap)),
            ("lineClamp", self.line_clamp.map(Value::from)),
            ("tooltip", text(&self.tooltip)),
            ("description", text(&self.description)),
            ("emphasized", flag(self.emphasized)),
            ("muted", flag(self.muted)),
            ("uppercase", flag(self.uppercase)),
            ("translatable", flag(self.translatable)),
            ("copyable", self.copyable_wire()),
        ];
        m.extend(
            entries
                .into_iter()
                .filter_map(|(k, v)| v.map(|v| (k.to_string(), v))),
        );
    }

    fn copyable_wire(&self) -> Option<Value> {
        let (ref msg, dur) = *self.copyable.as_ref()?;
        let mut cp = Map::new();
        cp.insert("message".into(), Value::String(msg.clone()));
        cp.insert("duration".into(), Value::Number(dur.into()));
        Some(Value::Object(cp))
    }

    fn editable_wire(&self) -> Option<Value> {
        let as_kind = self.editable_as.as_ref()?;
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
        Some(Value::Object(ed))
    }
}
