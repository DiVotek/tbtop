use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Closed vocabulary of server effects interpreted by `@tbtop/inertia-admin`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Effect {
    #[serde(rename = "notify")]
    Notify { message: String, level: String },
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
    HaltModal { message: String, level: String },
    #[serde(rename = "copyToClipboard")]
    CopyToClipboard { text: String },
}

/// Ordered list of effects returned by form/action handlers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Effects(Vec<Effect>);

impl Effects {
    pub fn make() -> Self {
        Self::default()
    }

    pub fn notify(mut self, message: impl Into<String>) -> Self {
        self.0.push(Effect::Notify {
            message: message.into(),
            level: "success".into(),
        });
        self
    }

    pub fn notify_level(mut self, message: impl Into<String>, level: impl Into<String>) -> Self {
        self.0.push(Effect::Notify {
            message: message.into(),
            level: level.into(),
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
            _ => Map::new(),
        };
        self.0.push(Effect::SetFormData { data: map });
        self
    }

    pub fn halt_modal(mut self, message: impl Into<String>) -> Self {
        self.0.push(Effect::HaltModal {
            message: message.into(),
            level: "error".into(),
        });
        self
    }

    pub fn halt_modal_level(
        mut self,
        message: impl Into<String>,
        level: impl Into<String>,
    ) -> Self {
        self.0.push(Effect::HaltModal {
            message: message.into(),
            level: level.into(),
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

    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("Effects serialization is infallible")
    }
}
