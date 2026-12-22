//! Filter tabs above a table.

use serde_json::{Map, Value};

use crate::dsl::node::{Icon, IconPosition};

/// Filter tab on a [`TableBuilder`](super::TableBuilder).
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
