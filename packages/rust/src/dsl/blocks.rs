use std::collections::BTreeMap;

use pulldown_cmark::{Options, Parser, html};
use serde_json::{Map, Value};

use super::cond::Cond;
use super::node::{ColumnsSpec, IntoNode, Node};

/// Static text block (`displayText`). Heading = `.variant("heading")`.
#[derive(Debug, Clone)]
pub struct TextBlock {
    content: String,
    variant: String,
    meta: Map<String, Value>,
    included: bool,
}

impl TextBlock {
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            variant: "body".into(),
            meta: Map::new(),
            included: true,
        }
    }

    pub fn variant(mut self, variant: impl Into<String>) -> Self {
        self.variant = variant.into();
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }

    pub fn hidden_if(mut self, cond: Cond) -> Self {
        self.meta.insert("hiddenIf".into(), cond.to_value());
        self
    }
}

impl IntoNode for TextBlock {
    fn into_node(self) -> Node {
        let mut opts = Map::new();
        opts.insert("content".into(), Value::String(self.content));
        opts.insert("variant".into(), Value::String(self.variant));
        Node::with_parts("displayText", opts, None, self.meta).when(self.included)
    }
}

/// HTML block (`displayHtml`), sanitized via `ammonia` unless `.trusted()` is called.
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
            Value::String(message.unwrap_or("Copied").into()),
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

    /// Formats minor units (e.g. `12345` cents -> `"123.45 USD"`).
    pub fn money(mut self, currency: impl Into<String>) -> Self {
        self.kind = Some("money".into());
        let currency = currency.into();
        if let Some(cents) = self.value.as_i64() {
            let major = (cents as f64) / 100.0;
            self.value = Value::String(format!("{} {}", format_decimal(major, 2), currency));
        } else if let Some(cents) = self.value.as_f64() {
            let major = cents / 100.0;
            self.value = Value::String(format!("{} {}", format_decimal(major, 2), currency));
        }
        self
    }

    /// Formats a date string using PHP-style format (`Y-m-d`, `H:i`, etc.).
    pub fn date(mut self, format: &str) -> Self {
        self.kind = Some("date".into());
        if let Some(raw) = self.value.as_str() {
            self.value = Value::String(format_php_date(raw, format));
        }
        self
    }

    /// Formats a number with `decimals` fractional digits and thousands separators.
    pub fn number(mut self, decimals: usize) -> Self {
        self.kind = Some("number".into());
        if let Some(n) = self.value.as_f64() {
            self.value = Value::String(format_decimal(n, decimals));
        }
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

/// Formats a floating-point number with thousands commas and fixed decimal places.
pub fn format_decimal(n: f64, decimals: usize) -> String {
    let negative = n < 0.0;
    let abs = n.abs();
    let formatted = format!("{abs:.decimals$}");
    let (int_part, frac_part) = match formatted.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (formatted.as_str(), None),
    };
    let mut with_commas = String::new();
    for (idx, ch) in int_part.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            with_commas.push(',');
        }
        with_commas.push(ch);
    }
    let int_formatted: String = with_commas.chars().rev().collect();
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(&int_formatted);
    if let Some(frac) = frac_part {
        out.push('.');
        out.push_str(frac);
    }
    out
}

/// Formats common date/datetime strings using PHP `date()` format tokens.
pub fn format_php_date(raw: &str, format: &str) -> String {
    use chrono::{NaiveDate, NaiveDateTime};

    let dt = NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(raw, "%Y-%m-%dT%H:%M:%S"))
        .or_else(|_| chrono::DateTime::parse_from_rfc3339(raw).map(|d| d.naive_utc()))
        .or_else(|_| {
            NaiveDate::parse_from_str(raw, "%Y-%m-%d")
                .map(|d| d.and_hms_opt(0, 0, 0).expect("valid midnight"))
        });

    let Ok(dt) = dt else {
        return raw.to_string();
    };

    let mut chrono_fmt = String::new();
    for ch in format.chars() {
        match ch {
            'Y' => chrono_fmt.push_str("%Y"),
            'y' => chrono_fmt.push_str("%y"),
            'm' => chrono_fmt.push_str("%m"),
            'd' => chrono_fmt.push_str("%d"),
            'H' => chrono_fmt.push_str("%H"),
            'i' => chrono_fmt.push_str("%M"),
            's' => chrono_fmt.push_str("%S"),
            'M' => chrono_fmt.push_str("%b"),
            'F' => chrono_fmt.push_str("%B"),
            '%' => chrono_fmt.push_str("%%"),
            other => chrono_fmt.push(other),
        }
    }
    dt.format(&chrono_fmt).to_string()
}
