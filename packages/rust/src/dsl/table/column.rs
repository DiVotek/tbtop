//! Table columns: display formatting, inline editing, export and search options.

use std::future::Future;
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::error::AdminError;

use crate::dsl::blocks::{BadgeSpec, TextBlock};
use crate::dsl::callback::{Callback, CallbackData, decoding, field_error};
use crate::dsl::context::AuthUser;
use crate::dsl::effects::Effects;
use crate::dsl::fields::{FieldOption, num_value};
use crate::dsl::node::IntoNode;
use crate::dsl::rules::{IntoRules, Rule, append_rules, to_constraints};

use super::Summary;

/// Per-row value computed while rows are projected (record URLs, links). Synchronous:
/// it runs for every row of every page.
pub type RowFn = Arc<dyn Fn(&Map<String, Value>) -> Value + Send + Sync>;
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
    /// Checks an edit fits the hook's value type before the driver stores it.
    pub(crate) on_save_check: Option<InlineSaveCheck>,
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
            on_save_check: None,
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
