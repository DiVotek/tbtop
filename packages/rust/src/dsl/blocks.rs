use std::collections::BTreeMap;

use pulldown_cmark::{Options, Parser, html};
use serde_json::{Map, Value};

use super::cond::Cond;
use super::enums::TextVariant;
use super::format::kind_format;
use super::node::{ColumnsSpec, IntoNode, Node};

/// Static text block (`displayText`). Heading = `.variant(TextVariant::Heading)`.
#[must_use]
#[derive(Debug, Clone)]
pub struct TextBlock {
    content: String,
    variant: TextVariant,
    meta: Map<String, Value>,
    included: bool,
}

impl TextBlock {
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            variant: TextVariant::Body,
            meta: Map::new(),
            included: true,
        }
    }

    /// Typography variant.
    pub fn variant(mut self, variant: TextVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }

    pub fn hidden_if(mut self, cond: Cond) -> Self {
        self.meta.insert("hiddenIf".into(), cond.into_value());
        self
    }
}

impl IntoNode for TextBlock {
    fn into_node(self) -> Node {
        let mut opts = Map::new();
        opts.insert("content".into(), Value::String(self.content));
        opts.insert("variant".into(), self.variant.as_str().into());
        Node::with_parts("displayText", opts, None, self.meta).when(self.included)
    }
}

/// HTML block (`displayHtml`), sanitized via `ammonia` unless `.trusted()` is called.
#[must_use]
#[derive(Debug, Clone)]
pub struct HtmlBlock {
    html: String,
    trusted: bool,
    meta: Map<String, Value>,
    included: bool,
}

impl HtmlBlock {
    pub fn new(html: impl Into<String>) -> Self {
        Self {
            html: html.into(),
            trusted: false,
            meta: Map::new(),
            included: true,
        }
    }

    pub fn trusted(mut self) -> Self {
        self.trusted = true;
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }
}

impl IntoNode for HtmlBlock {
    fn into_node(self) -> Node {
        let rendered = if self.trusted {
            self.html
        } else {
            ammonia::clean(&self.html)
        };
        let mut opts = Map::new();
        opts.insert("html".into(), Value::String(rendered));
        Node::with_parts("displayHtml", opts, None, self.meta).when(self.included)
    }
}

/// Markdown block rendered server-side to sanitized HTML (`displayHtml`).
#[must_use]
#[derive(Debug, Clone)]
pub struct MarkdownBlock {
    content: String,
    allow_html: bool,
    included: bool,
}

impl MarkdownBlock {
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            allow_html: false,
            included: true,
        }
    }

    pub fn allow_html(mut self) -> Self {
        self.allow_html = true;
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }
}

impl IntoNode for MarkdownBlock {
    fn into_node(self) -> Node {
        let mut options = Options::empty();
        options.insert(Options::ENABLE_STRIKETHROUGH);
        options.insert(Options::ENABLE_TABLES);
        let parser = Parser::new_ext(&self.content, options);
        let mut html_buf = String::new();
        html::push_html(&mut html_buf, parser);
        let rendered = if self.allow_html {
            html_buf
        } else {
            ammonia::clean(&html_buf)
        };
        let mut opts = Map::new();
        opts.insert("html".into(), Value::String(rendered));
        Node::with_parts("displayHtml", opts, None, Map::new()).when(self.included)
    }
}

/// Inline alert/callout (`displayAlert`).
#[must_use]
#[derive(Debug, Clone)]
pub struct AlertBlock {
    message: String,
    variant: Option<String>,
    title: Option<String>,
    included: bool,
}

impl AlertBlock {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            variant: None,
            title: None,
            included: true,
        }
    }

    pub fn variant(mut self, variant: impl Into<String>) -> Self {
        self.variant = Some(variant.into());
        self
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }
}

impl IntoNode for AlertBlock {
    fn into_node(self) -> Node {
        let mut opts = Map::new();
        opts.insert("message".into(), Value::String(self.message));
        if let Some(v) = self.variant {
            opts.insert("variant".into(), Value::String(v));
        }
        if let Some(t) = self.title {
            opts.insert("title".into(), Value::String(t));
        }
        Node::with_parts("displayAlert", opts, None, Map::new()).when(self.included)
    }
}

/// Badge mapping entry for [`DisplayValueBlock::badge`] and `Column::badge`.
#[must_use]
#[derive(Debug, Clone)]
pub struct BadgeSpec {
    pub label: Option<String>,
    pub color: Option<String>,
}

impl BadgeSpec {
    pub fn new(label: impl Into<String>, color: impl Into<String>) -> Self {
        Self {
            label: Some(label.into()),
            color: Some(color.into()),
        }
    }
}

/// Icon mapping entry for [`DisplayValueBlock::icon`].
#[must_use]
#[derive(Debug, Clone)]
pub struct IconMapSpec {
    pub icon: String,
    pub color: Option<String>,
}

impl IconMapSpec {
    pub fn new(icon: impl Into<String>, color: Option<&str>) -> Self {
        Self {
            icon: icon.into(),
            color: color.map(String::from),
        }
    }
}

/// Single read-only formatted value (`displayValue`).
#[must_use]
#[derive(Debug, Clone)]
pub struct DisplayValueBlock {
    value: Value,
    kind: Option<String>,
    extra: Map<String, Value>,
    meta: Map<String, Value>,
    included: bool,
}

impl DisplayValueBlock {
    pub fn new(value: impl Into<Value>) -> Self {
        Self {
            value: value.into(),
            kind: None,
            extra: Map::new(),
            meta: Map::new(),
            included: true,
        }
    }

    /// Renders a copy-to-clipboard button next to the displayed value.
    pub fn copyable(mut self, message: Option<&str>) -> Self {
        let mut cp = Map::new();
        cp.insert(
            "message".into(),
            Value::String(crate::server::translate::text(message.unwrap_or("Copied"))),
        );
        cp.insert("duration".into(), Value::Number(2000_u64.into()));
        self.extra.insert("copyable".into(), Value::Object(cp));
        self
    }

    /// Renders a copy-to-clipboard button with custom toast message and duration (ms).
    pub fn copyable_with(mut self, message: impl Into<String>, duration_ms: u64) -> Self {
        let mut cp = Map::new();
        cp.insert("message".into(), Value::String(message.into()));
        cp.insert("duration".into(), Value::Number(duration_ms.into()));
        self.extra.insert("copyable".into(), Value::Object(cp));
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.meta
            .insert("label".into(), Value::String(label.into()));
        self
    }

    pub fn field(mut self, field: impl Into<String>) -> Self {
        self.extra
            .insert("field".into(), Value::String(field.into()));
        self
    }

    pub fn badge(
        mut self,
        entries: impl IntoIterator<Item = (impl Into<String>, BadgeSpec)>,
    ) -> Self {
        self.kind = Some("badge".into());
        let mut colors = Map::new();
        let mut labels = Map::new();
        for (key, spec) in entries {
            let key = key.into();
            if let Some(c) = spec.color {
                colors.insert(key.clone(), Value::String(c));
            }
            if let Some(l) = spec.label {
                labels.insert(key, Value::String(l));
            }
        }
        let mut badge = Map::new();
        if !colors.is_empty() {
            badge.insert("colors".into(), Value::Object(colors));
        }
        if !labels.is_empty() {
            badge.insert("labels".into(), Value::Object(labels));
        }
        self.extra.insert("badge".into(), Value::Object(badge));
        self
    }

    pub fn boolean(mut self, true_color: Option<&str>, false_color: Option<&str>) -> Self {
        self.kind = Some("boolean".into());
        let mut cfg = Map::new();
        if let Some(c) = true_color {
            cfg.insert("trueColor".into(), Value::String(c.into()));
        }
        if let Some(c) = false_color {
            cfg.insert("falseColor".into(), Value::String(c.into()));
        }
        self.extra.insert("boolean".into(), Value::Object(cfg));
        self
    }

    pub fn icon(mut self, entries: impl IntoIterator<Item = (String, IconMapSpec)>) -> Self {
        self.kind = Some("icon".into());
        let mut map = Map::new();
        for (key, spec) in entries {
            let mut item = Map::new();
            item.insert("icon".into(), Value::String(spec.icon));
            if let Some(c) = spec.color {
                item.insert("color".into(), Value::String(c));
            }
            map.insert(key, Value::Object(item));
        }
        self.extra.insert("iconMap".into(), Value::Object(map));
        self
    }

    /// Formats minor units (e.g. `12345` cents -> `"123.45 USD"`), as a `money` column does.
    pub fn money(self, currency: impl Into<String>) -> Self {
        self.format_as("money", "currency", Value::String(currency.into()))
    }

    /// Formats a date with a PHP format (`Y-m-d`, `d.m.Y H:i`), as a `date` column does.
    pub fn date(self, format: &str) -> Self {
        self.format_as("date", "format", Value::String(format.into()))
    }

    /// Formats a number with `decimals` fractional digits and thousands separators.
    pub fn number(self, decimals: usize) -> Self {
        self.format_as("number", "decimals", Value::from(decimals))
    }

    /// Sets `kind` and bakes the value through [`kind_format`], like PHP's `KindFormat`.
    fn format_as(mut self, kind: &str, key: &str, meta: Value) -> Self {
        self.kind = Some(kind.into());
        let meta: Map<String, Value> = [(key.to_string(), meta)].into_iter().collect();
        self.value = kind_format(kind, &meta, &self.value);
        self
    }

    pub fn column_span(mut self, span: impl Into<ColumnsSpec>) -> Self {
        self.meta.insert("colSpan".into(), span.into().to_value());
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }
}

impl IntoNode for DisplayValueBlock {
    fn into_node(self) -> Node {
        let mut opts = Map::new();
        opts.insert("value".into(), self.value);
        if let Some(k) = self.kind {
            opts.insert("kind".into(), Value::String(k));
        }
        for (k, v) in self.extra {
            opts.insert(k, v);
        }
        Node::with_parts("displayValue", opts, None, self.meta).when(self.included)
    }
}

/// Read-only image or download link (`displayImage`).
#[must_use]
#[derive(Debug, Clone)]
pub struct DisplayImageBlock {
    src: String,
    extra: Map<String, Value>,
    included: bool,
}

impl DisplayImageBlock {
    pub fn new(src: impl Into<String>) -> Self {
        Self {
            src: src.into(),
            extra: Map::new(),
            included: true,
        }
    }

    pub fn alt(mut self, alt: impl Into<String>) -> Self {
        self.extra.insert("alt".into(), Value::String(alt.into()));
        self
    }

    pub fn caption(mut self, caption: impl Into<String>) -> Self {
        self.extra
            .insert("caption".into(), Value::String(caption.into()));
        self
    }

    pub fn circular(mut self) -> Self {
        self.extra
            .insert("shape".into(), Value::String("circular".into()));
        self
    }

    pub fn square(mut self) -> Self {
        self.extra
            .insert("shape".into(), Value::String("square".into()));
        self
    }

    pub fn as_link(mut self) -> Self {
        self.extra.insert("asLink".into(), Value::Bool(true));
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }
}

impl IntoNode for DisplayImageBlock {
    fn into_node(self) -> Node {
        let mut opts = Map::new();
        opts.insert("src".into(), Value::String(self.src));
        for (k, v) in self.extra {
            opts.insert(k, v);
        }
        Node::with_parts("displayImage", opts, None, Map::new()).when(self.included)
    }
}

/// Read-only Lexical state (`displayRichtext`).
#[must_use]
#[derive(Debug, Clone)]
pub struct DisplayRichtextBlock {
    state: Value,
    included: bool,
}

impl DisplayRichtextBlock {
    pub fn new(state: Value) -> Self {
        Self {
            state,
            included: true,
        }
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }
}

impl IntoNode for DisplayRichtextBlock {
    fn into_node(self) -> Node {
        let mut opts = Map::new();
        opts.insert("state".into(), self.state);
        Node::with_parts("displayRichtext", opts, None, Map::new()).when(self.included)
    }
}

/// Read-only key/value pairs (`displayKeyValue`).
#[must_use]
#[derive(Debug, Clone)]
pub struct DisplayKeyValueBlock {
    entries: Map<String, Value>,
    included: bool,
}

impl DisplayKeyValueBlock {
    pub fn new(entries: impl IntoIterator<Item = (impl Into<String>, impl Into<Value>)>) -> Self {
        let mut map = Map::new();
        for (k, v) in entries {
            map.insert(k.into(), v.into());
        }
        Self {
            entries: map,
            included: true,
        }
    }

    pub fn from_pairs<K, V>(pairs: impl IntoIterator<Item = (K, V)>) -> Self
    where
        K: Into<String>,
        V: Into<Value>,
    {
        let mut entries = Map::new();
        for (k, v) in pairs {
            entries.insert(k.into(), v.into());
        }
        Self {
            entries,
            included: true,
        }
    }

    pub fn from_btree(map: BTreeMap<String, Value>) -> Self {
        let mut entries = Map::new();
        for (k, v) in map {
            entries.insert(k, v);
        }
        Self {
            entries,
            included: true,
        }
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }
}

impl IntoNode for DisplayKeyValueBlock {
    fn into_node(self) -> Node {
        let mut opts = Map::new();
        opts.insert("entries".into(), Value::Object(self.entries));
        Node::with_parts("displayKeyValue", opts, None, Map::new()).when(self.included)
    }
}
