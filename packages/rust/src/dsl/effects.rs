//! Closed vocabulary of server effects returned by form/action handlers.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Severity of a `notify` toast or `haltModal` message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotifyLevel {
    /// Neutral information.
    Info,
    /// Success (the `notify` default).
    #[default]
    Success,
    /// Error (the `haltModal` default).
    Error,
    /// Warning.
    Warning,
}

/// Closed vocabulary of server effects interpreted by `@tbtop/inertia-admin`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Effect {
    #[serde(rename = "notify")]
    Notify { message: String, level: NotifyLevel },
    #[serde(rename = "redirect")]
    Redirect { href: String },
    #[serde(rename = "refreshTable")]
    RefreshTable {
        #[serde(skip_serializing_if = "Option::is_none")]
        table: Option<String>,
    },
    #[serde(rename = "resetForm")]
    ResetForm {
        #[serde(skip_serializing_if = "Option::is_none")]
        form: Option<String>,
    },
    #[serde(rename = "closeModal")]
    CloseModal,
    #[serde(rename = "setFormData")]
    SetFormData { data: Map<String, Value> },
    #[serde(rename = "haltModal")]
    HaltModal { message: String, level: NotifyLevel },
    #[serde(rename = "copyToClipboard")]
    CopyToClipboard { text: String },
}

/// Ordered list of effects returned by form/action handlers.
#[must_use]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Effects(Vec<Effect>);

impl Effects {
    /// An empty effect list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Success toast.
    pub fn notify(mut self, message: impl Into<String>) -> Self {
        self.0.push(Effect::Notify {
            message: message.into(),
            level: NotifyLevel::Success,
        });
        self
    }

    /// Toast with an explicit level.
    pub fn notify_level(mut self, message: impl Into<String>, level: NotifyLevel) -> Self {
        self.0.push(Effect::Notify {
            message: message.into(),
            level,
        });
        self
    }

    pub fn redirect(mut self, href: impl Into<String>) -> Self {
        self.0.push(Effect::Redirect { href: href.into() });
        self
    }

    pub fn refresh_table(mut self, table: impl Into<String>) -> Self {
        self.0.push(Effect::RefreshTable {
            table: Some(table.into()),
        });
        self
    }

    pub fn refresh_all_tables(mut self) -> Self {
        self.0.push(Effect::RefreshTable { table: None });
        self
    }

    pub fn reset_form(mut self, form: impl Into<String>) -> Self {
        self.0.push(Effect::ResetForm {
            form: Some(form.into()),
        });
        self
    }

    pub fn reset_all_forms(mut self) -> Self {
        self.0.push(Effect::ResetForm { form: None });
        self
    }

    pub fn close_modal(mut self) -> Self {
        self.0.push(Effect::CloseModal);
        self
    }

    /// Patches client form state with any serializable struct, `Map<String, Value>`, or `json!({...})`.
    pub fn set_form_data(mut self, data: impl Serialize) -> Self {
        let map = match serde_json::to_value(data) {
            Ok(Value::Object(m)) => m,
            Ok(other) => panic!("set_form_data expects a JSON object, got {other}"),
            Err(err) => panic!("set_form_data payload failed to serialize: {err}"),
        };
        self.0.push(Effect::SetFormData { data: map });
        self
    }

    pub fn halt_modal(mut self, message: impl Into<String>) -> Self {
        self.0.push(Effect::HaltModal {
            message: message.into(),
            level: NotifyLevel::Error,
        });
        self
    }

    pub fn halt_modal_level(mut self, message: impl Into<String>, level: NotifyLevel) -> Self {
        self.0.push(Effect::HaltModal {
            message: message.into(),
            level,
        });
        self
    }

    pub fn copy_to_clipboard(mut self, text: impl Into<String>) -> Self {
        self.0.push(Effect::CopyToClipboard { text: text.into() });
        self
    }

    pub fn effects(&self) -> &[Effect] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Serializes the effect list into its wire array.
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("Effects serialization is infallible")
    }
}
