//! Option lists and their callbacks: static options, async search and hydration,
//! creatable mini-forms, disabled date ranges and embedded fields.

use std::sync::Arc;

use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::dsl::callback::Callback;
use crate::dsl::node::serialize_detached;

use super::FieldBuilder;

/// How an option renders beyond its label.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OptionDisplay {
    /// An image with an optional subtitle.
    Image {
        /// Image URL.
        image: String,
        /// Line under the label.
        #[serde(skip_serializing_if = "Option::is_none")]
        subtitle: Option<String>,
    },
    /// Trusted HTML.
    Html {
        /// The markup.
        html: String,
    },
}

/// Option entry for `select`, `radio`, `checkboxlist`, `togglebuttons`, and `in` filters.
#[must_use]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldOption {
    /// Stored value.
    pub value: String,
    /// Shown label.
    pub label: String,
    /// Secondary text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Whether the option can be picked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    /// Rich rendering.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<OptionDisplay>,
}

impl FieldOption {
    /// An option storing `value` and showing `label`.
    pub fn new(value: impl ToString, label: impl Into<String>) -> Self {
        Self {
            value: value.to_string(),
            label: label.into(),
            description: None,
            disabled: None,
            display: None,
        }
    }

    /// Secondary text under the label.
    pub fn description(mut self, desc: impl Into<String>) -> Self {
        self.description = Some(desc.into());
        self
    }

    /// Whether the option can be picked.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = Some(disabled);
        self
    }

    /// Renders an image (and optional subtitle) with the option.
    pub fn display_image(mut self, image: impl Into<String>, subtitle: Option<&str>) -> Self {
        self.display = Some(OptionDisplay::Image {
            image: image.into(),
            subtitle: subtitle.map(String::from),
        });
        self
    }

    /// Renders trusted HTML with the option.
    pub fn display_html(mut self, html: impl Into<String>) -> Self {
        self.display = Some(OptionDisplay::Html { html: html.into() });
        self
    }

    /// Serializes the option into its wire object.
    #[must_use]
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("FieldOption serialization is infallible")
    }
}

/// Disabled date range entry for `daterange` (open-ended when a bound is `None`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisabledRange {
    /// First disabled day (`Y-m-d`).
    pub from: Option<String>,
    /// Last disabled day (`Y-m-d`).
    pub to: Option<String>,
}

impl DisabledRange {
    /// A range between two optional bounds.
    #[must_use]
    pub fn new(from: Option<&str>, to: Option<&str>) -> Self {
        Self {
            from: from.map(String::from),
            to: to.map(String::from),
        }
    }

    /// Serializes the range into its wire object.
    #[must_use]
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("DisabledRange serialization is infallible")
    }
}

/// Embeddable block definition for `richtext`.
#[must_use]
#[derive(Debug, Clone, Serialize)]
pub struct Embed {
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
    #[serde(serialize_with = "serialize_fields")]
    fields: Vec<FieldBuilder>,
}

fn serialize_fields<S: Serializer>(fields: &[FieldBuilder], ser: S) -> Result<S::Ok, S::Error> {
    serialize_detached(fields.to_vec()).serialize(ser)
}

impl Embed {
    /// An embed of the given block kind.
    pub fn new(kind: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            label: None,
            icon: None,
            summary: None,
            fields: Vec::new(),
        }
    }

    /// Toolbar label.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Toolbar icon.
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Field whose value summarizes a collapsed embed.
    pub fn summary(mut self, field: impl Into<String>) -> Self {
        self.summary = Some(field.into());
        self
    }

    /// The embed's fields.
    pub fn fields(mut self, fields: impl IntoIterator<Item = impl Into<FieldBuilder>>) -> Self {
        self.fields = fields.into_iter().map(Into::into).collect();
        self
    }
}

/// Async option search: `(search, deps)` -> options.
pub type OptionsQueryFn = Callback<(String, Map<String, Value>), Vec<FieldOption>>;
/// Option hydration: `(stored values, deps)` -> options.
pub type OptionsLoadFn = Callback<(Vec<Value>, Map<String, Value>), Vec<FieldOption>>;
/// Creatable mini-form handler: `(validated data, deps)` -> the created option.
pub type CreatableFn = Callback<(Map<String, Value>, Map<String, Value>), Value>;
/// Disabled ranges for a record or dependency map. Synchronous because it also
/// runs while the page renders.
pub type DisabledRangesFn = Arc<dyn Fn(&Map<String, Value>) -> Vec<DisabledRange> + Send + Sync>;
