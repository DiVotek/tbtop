use std::future::Future;
use std::sync::Arc;

use futures::future::BoxFuture;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::error::AdminError;

use super::action::ActionBuilder;
use super::blocks::{
    AlertBlock, DisplayImageBlock, DisplayKeyValueBlock, DisplayRichtextBlock, DisplayValueBlock,
    HtmlBlock, MarkdownBlock, TextBlock,
};
use super::context::AuthUser;
use super::effects::Effects;
use super::fields::FieldBuilder;
use super::node::{IntoNode, Node};
use super::rules::Rule;
use super::s::Registry;
use super::table::TableBuilder;
use super::widgets::{ChartBuilder, ListBuilder, LiveRegion, Stat};

/// Payload passed to form submit handlers.
#[derive(Debug, Clone, Default)]
pub struct FormSubmitCtx {
    pub data: Map<String, Value>,
    pub user: Option<AuthUser>,
}

impl FormSubmitCtx {
    /// Deserializes the submitted form payload into a typed `serde` struct.
    pub fn data_as<T: DeserializeOwned>(&self) -> Result<T, AdminError> {
        Ok(serde_json::from_value(Value::Object(self.data.clone()))?)
    }
}

pub type FormSubmitFn =
    Arc<dyn Fn(FormSubmitCtx) -> BoxFuture<'static, Result<Effects, AdminError>> + Send + Sync>;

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

macro_rules! impl_form_child_from_node_builder {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl From<$ty> for FormChild {
                fn from(b: $ty) -> Self {
                    Self::Node(b.into_node())
                }
            }
        )+
    };
}

impl_form_child_from_node_builder!(
    TextBlock,
    HtmlBlock,
    MarkdownBlock,
    AlertBlock,
    DisplayValueBlock,
    DisplayImageBlock,
    DisplayRichtextBlock,
    DisplayKeyValueBlock,
    Stat,
    ChartBuilder,
    ListBuilder,
    TableBuilder,
);

/// Converts a single child, array, `Vec`, or heterogeneous tuple of `impl Into<FormChild>`
/// into `Vec<FormChild>`, removing `FormChild::Field(...)` / `FormChild::Node(...)` boilerplate.
pub trait IntoFormChildren {
    fn into_form_children(self) -> Vec<FormChild>;
}

impl IntoFormChildren for () {
    fn into_form_children(self) -> Vec<FormChild> {
        Vec::new()
    }
}

impl<T: Into<FormChild>> IntoFormChildren for Vec<T> {
    fn into_form_children(self) -> Vec<FormChild> {
        self.into_iter().map(Into::into).collect()
    }
}

impl<T: Into<FormChild>, const N: usize> IntoFormChildren for [T; N] {
    fn into_form_children(self) -> Vec<FormChild> {
        self.into_iter().map(Into::into).collect()
    }
}

macro_rules! impl_single_form_child {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl IntoFormChildren for $ty {
                fn into_form_children(self) -> Vec<FormChild> {
                    vec![self.into()]
                }
            }
        )+
    };
}

impl_single_form_child!(
    FormChild,
    FieldBuilder,
    LiveRegion,
    ActionBuilder,
    Node,
    TextBlock,
    HtmlBlock,
    MarkdownBlock,
    AlertBlock,
    DisplayValueBlock,
    DisplayImageBlock,
    DisplayRichtextBlock,
    DisplayKeyValueBlock,
    Stat,
    ChartBuilder,
    ListBuilder,
    TableBuilder,
);

macro_rules! impl_into_form_children_tuples {
    ($($name:ident : $idx:tt),+) => {
        impl<$($name: Into<FormChild>),+> IntoFormChildren for ($($name,)+) {
            fn into_form_children(self) -> Vec<FormChild> {
                vec![$(self.$idx.into()),+]
            }
        }
    };
}

impl_into_form_children_tuples!(T0: 0);
impl_into_form_children_tuples!(T0: 0, T1: 1);
impl_into_form_children_tuples!(T0: 0, T1: 1, T2: 2);
impl_into_form_children_tuples!(T0: 0, T1: 1, T2: 2, T3: 3);
impl_into_form_children_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4);
impl_into_form_children_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5);
impl_into_form_children_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6);
impl_into_form_children_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7);
impl_into_form_children_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8);
impl_into_form_children_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8, T9: 9);
impl_into_form_children_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8, T9: 9, T10: 10);
impl_into_form_children_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8, T9: 9, T10: 10, T11: 11);
impl_into_form_children_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8, T9: 9, T10: 10, T11: 11, T12: 12);
impl_into_form_children_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8, T9: 9, T10: 10, T11: 11, T12: 12, T13: 13);
impl_into_form_children_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8, T9: 9, T10: 10, T11: 11, T12: 12, T13: 13, T14: 14);
impl_into_form_children_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8, T9: 9, T10: 10, T11: 11, T12: 12, T13: 13, T14: 14, T15: 15);

/// Fluent builder for a `form` node.
#[derive(Clone)]
pub struct FormBuilder {
    pub name: String,
    pub children: Vec<FormChild>,
    pub record: Map<String, Value>,
    pub submit_handler: Option<FormSubmitFn>,
    pub unsaved_guard: Option<bool>,
    included: bool,
    pub(crate) registry: Option<Registry>,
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
    pub fn new(name: impl Into<String>, children: impl IntoFormChildren) -> Self {
        Self {
            name: name.into(),
            children: children.into_form_children(),
            record: Map::new(),
            submit_handler: None,
            unsaved_guard: None,
            included: true,
            registry: None,
        }
    }

    /// Appends another child (field, live region, action, or layout/display node) to the form.
    pub fn add(mut self, child: impl Into<FormChild>) -> Self {
        self.children.push(child.into());
        self
    }

    /// Sets initial form values from any `serde::Serialize` struct, `Map<String, Value>`, or `json!({...})`.
    pub fn record(mut self, record: impl Serialize) -> Self {
        if let Ok(Value::Object(map)) = serde_json::to_value(record) {
            self.record = map;
        }
        self
    }

    /// Backwards-compatible alias for [`FormBuilder::record`].
    pub fn record_json(self, value: Value) -> Self {
        self.record(value)
    }

    pub fn on_submit(
        self,
        handler: impl Fn(FormSubmitCtx) -> Effects + Send + Sync + 'static,
    ) -> Self {
        let f = Arc::new(handler);
        self.on_submit_async(move |ctx| {
            let f = Arc::clone(&f);
            async move { Ok(f(ctx)) }
        })
    }

    /// Async form submit handler (no `Box::pin` required).
    pub fn on_submit_async<Fut>(
        mut self,
        handler: impl Fn(FormSubmitCtx) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        let h = Arc::new(handler);
        self.submit_handler = Some(Arc::new(move |ctx| {
            let h = Arc::clone(&h);
            Box::pin(async move { h(ctx).await })
        }));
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

    pub fn guard_unsaved(mut self, enabled: bool) -> Self {
        self.unsaved_guard = Some(enabled);
        self
    }

    /// Iterates all fields in this form, including fields nested inside `section`/`grid`/`stack`/`row`/`tabs`.
    pub fn all_fields(&self) -> Vec<&FieldBuilder> {
        let mut out = Vec::new();
        for child in &self.children {
            match child {
                FormChild::Field(f) => out.push(f),
                FormChild::Node(n) => {
                    for f in &n.attached_fields {
                        out.push(f);
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Iterates all live regions in this form, including those nested inside layout containers.
    pub fn all_live_regions(&self) -> Vec<&LiveRegion> {
        let mut out = Vec::new();
        for child in &self.children {
            match child {
                FormChild::LiveRegion(r) => out.push(r),
                FormChild::Node(n) => {
                    for r in &n.attached_live_regions {
                        out.push(r);
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Collects all validation rules across fields in this form (including nested layout containers and repeaters).
    pub fn collect_rules(&self) -> Map<String, Value> {
        let mut rules = Map::new();
        for field in self.all_fields() {
            collect_field_rules("", field, &mut rules);
        }
        rules
    }

    /// Collects validation rules as `(field_path, rules)` entries, repeater rows as
    /// `parent.*.child`. A rule-less field gets `nullable` so it stays in the validated data.
    pub fn field_rule_entries(&self) -> Vec<(String, Vec<Rule>)> {
        rule_entries_of(self.all_fields())
    }

    /// Finds a field builder by name (including inside nested layout containers and repeaters).
    pub fn find_field(&self, name: &str) -> Option<&FieldBuilder> {
        for f in self.all_fields() {
            if f.name == name {
                return Some(f);
            }
            for nested in &f.nested_fields {
                if nested.name == name {
                    return Some(nested);
                }
            }
        }
        None
    }

    /// Finds a live region by name inside this form (including inside nested layout containers).
    pub fn find_live_region(&self, name: &str) -> Option<&LiveRegion> {
        self.all_live_regions().into_iter().find(|r| r.name == name)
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
                    .map(|rule| Value::String(rule.to_rule_string()))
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

/// The `(field_path, rules)` entries of `fields` (see [`FormBuilder::field_rule_entries`]).
pub fn rule_entries_of<'a>(
    fields: impl IntoIterator<Item = &'a FieldBuilder>,
) -> Vec<(String, Vec<Rule>)> {
    let mut out = Vec::new();
    for field in fields {
        collect_field_rule_entries("", field, &mut out);
    }
    out
}

fn collect_field_rule_entries(
    prefix: &str,
    field: &FieldBuilder,
    out: &mut Vec<(String, Vec<Rule>)>,
) {
    let path = if prefix.is_empty() {
        field.name.clone()
    } else {
        format!("{prefix}.{}", field.name)
    };
    let rules = if field.field_rules().is_empty() {
        vec![Rule::Nullable]
    } else {
        field.field_rules().to_vec()
    };
    out.push((path.clone(), rules));
    if field.kind == "repeater" {
        let item_prefix = format!("{path}.*");
        for nested in &field.nested_fields {
            collect_field_rule_entries(&item_prefix, nested, out);
        }
    }
}

impl IntoNode for FormBuilder {
    fn into_node(self) -> Node {
        if self.included
            && let Some(ref reg) = self.registry
        {
            for f in self.all_fields() {
                reg.fields
                    .write()
                    .expect("fields lock")
                    .insert(f.name.clone(), f.clone());
                for nested in &f.nested_fields {
                    reg.fields
                        .write()
                        .expect("fields lock")
                        .insert(nested.name.clone(), nested.clone());
                }
            }
            for r in self.all_live_regions() {
                reg.live_regions
                    .write()
                    .expect("live_regions lock")
                    .insert(r.name.clone(), r.clone());
            }
            reg.forms
                .write()
                .expect("forms lock")
                .insert(self.name.clone(), self.clone());
        }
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
