use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::{Map, Value};

use super::action::ActionBuilder;
use super::context::AuthUser;
use super::effects::Effects;
use super::fields::FieldBuilder;
use super::node::{IntoNode, Node};
use super::widgets::LiveRegion;

/// Payload passed to form submit handlers.
#[derive(Debug, Clone, Default)]
pub struct FormSubmitCtx {
    pub data: Map<String, Value>,
    pub user: Option<AuthUser>,
}

pub type FormSubmitFn =
    Arc<dyn Fn(FormSubmitCtx) -> BoxFuture<'static, Result<Effects, String>> + Send + Sync>;

/// Any child inside a [`FormBuilder`], preserving field rules, disabledRanges, and live regions.
#[derive(Clone)]
pub enum FormChild {
    Field(FieldBuilder),
    LiveRegion(LiveRegion),
    Action(ActionBuilder),
    Node(Node),
}

impl From<FieldBuilder> for FormChild {
    fn from(f: FieldBuilder) -> Self {
        Self::Field(f)
    }
}

impl From<LiveRegion> for FormChild {
    fn from(r: LiveRegion) -> Self {
        Self::LiveRegion(r)
    }
}

impl From<ActionBuilder> for FormChild {
    fn from(a: ActionBuilder) -> Self {
        Self::Action(a)
    }
}

impl From<Node> for FormChild {
    fn from(n: Node) -> Self {
        Self::Node(n)
    }
}

/// Fluent builder for a `form` node.
#[derive(Clone)]
pub struct FormBuilder {
    pub name: String,
    pub children: Vec<FormChild>,
    pub record: Map<String, Value>,
    pub submit_handler: Option<FormSubmitFn>,
    pub unsaved_guard: Option<bool>,
    included: bool,
}

impl std::fmt::Debug for FormBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FormBuilder")
            .field("name", &self.name)
            .field("children_len", &self.children.len())
            .finish()
    }
}

impl FormBuilder {
    pub fn new(name: impl Into<String>, children: Vec<FormChild>) -> Self {
        Self {
            name: name.into(),
            children,
            record: Map::new(),
            submit_handler: None,
            unsaved_guard: None,
            included: true,
        }
    }

    pub fn record(mut self, record: Map<String, Value>) -> Self {
        self.record = record;
        self
    }

    pub fn record_json(mut self, value: Value) -> Self {
        if let Value::Object(map) = value {
            self.record = map;
        }
        self
    }

    pub fn on_submit(
        self,
        handler: impl Fn(FormSubmitCtx) -> Effects + Send + Sync + 'static,
    ) -> Self {
        let f = Arc::new(handler);
        self.on_submit_async(move |ctx| {
            let f = Arc::clone(&f);
            Box::pin(async move { Ok(f(ctx)) })
        })
    }

    pub fn on_submit_async(
        mut self,
        handler: impl Fn(FormSubmitCtx) -> BoxFuture<'static, Result<Effects, String>>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.submit_handler = Some(Arc::new(handler));
        self
    }

    pub fn unsaved_guard(mut self, enabled: bool) -> Self {
        self.unsaved_guard = Some(enabled);
        self
    }

    pub fn push_child(&mut self, child: impl Into<FormChild>) {
        self.children.push(child.into());
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }

    /// Collects all validation rules across fields in this form (including nested repeaters).
    pub fn collect_rules(&self) -> Map<String, Value> {
        let mut rules = Map::new();
        for child in &self.children {
            if let FormChild::Field(field) = child {
                collect_field_rules("", field, &mut rules);
            }
        }
        rules
    }

    /// Collects validation rules as a `Vec<(field_path, Vec<rule_string>)>`.
    pub fn field_rule_entries(&self) -> Vec<(String, Vec<String>)> {
        let mut out = Vec::new();
        for child in &self.children {
            if let FormChild::Field(field) = child {
                collect_field_rule_entries("", field, &mut out);
            }
        }
        out
    }

    /// Finds a field builder by name (including inside repeaters).
    pub fn find_field(&self, name: &str) -> Option<&FieldBuilder> {
        for child in &self.children {
            if let FormChild::Field(f) = child {
                if f.name == name {
                    return Some(f);
                }
                for nested in &f.nested_fields {
                    if nested.name == name {
                        return Some(nested);
                    }
                }
            }
        }
        None
    }

    /// Finds a live region by name inside this form.
    pub fn find_live_region(&self, name: &str) -> Option<&LiveRegion> {
        for child in &self.children {
            if let FormChild::LiveRegion(r) = child
                && r.name == name
            {
                return Some(r);
            }
        }
        None
    }
}

fn collect_field_rules(prefix: &str, field: &FieldBuilder, out: &mut Map<String, Value>) {
    let path = if prefix.is_empty() {
        field.name.clone()
    } else {
        format!("{prefix}.{}", field.name)
    };
    if !field.field_rules().is_empty() {
        out.insert(
            path.clone(),
            Value::Array(
                field
                    .field_rules()
                    .iter()
                    .cloned()
                    .map(Value::String)
                    .collect(),
            ),
        );
    }
    if field.kind == "repeater" {
        let item_prefix = format!("{path}.*");
        for nested in &field.nested_fields {
            collect_field_rules(&item_prefix, nested, out);
        }
    }
}

fn collect_field_rule_entries(
    prefix: &str,
    field: &FieldBuilder,
    out: &mut Vec<(String, Vec<String>)>,
) {
    let path = if prefix.is_empty() {
        field.name.clone()
    } else {
        format!("{prefix}.{}", field.name)
    };
    if !field.field_rules().is_empty() {
        out.push((path.clone(), field.field_rules().to_vec()));
    }
    if field.kind == "repeater" {
        let item_prefix = format!("{path}.*");
        for nested in &field.nested_fields {
            collect_field_rule_entries(&item_prefix, nested, out);
        }
    }
}

impl IntoNode for FormBuilder {
    fn into_node(self) -> Node {
        let mut opts = Map::new();
        opts.insert("name".into(), Value::String(self.name.clone()));
        let mut serialized_children = Vec::with_capacity(self.children.len());
        for child in self.children {
            let node = match child {
                FormChild::Field(f) => f.materialize_with_record(&self.record),
                FormChild::LiveRegion(r) => r.materialize_with_record(&self.record),
                FormChild::Action(a) => a.into_node(),
                FormChild::Node(n) => n,
            };
            if node.is_included() {
                serialized_children.push(node.to_value());
            }
        }
        opts.insert("children".into(), Value::Array(serialized_children));
        if let Some(guard) = self.unsaved_guard {
            opts.insert("unsavedGuard".into(), Value::Bool(guard));
        }
        Node::with_parts("form", opts, Some(self.name), Map::new()).when(self.included)
    }
}
