//! Forms (`form` nodes): children, record, submit handler, and rule collection.

use std::future::Future;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::error::AdminError;

use super::action::ActionBuilder;
use super::blocks::{
    AlertBlock, DisplayImageBlock, DisplayKeyValueBlock, DisplayRichtextBlock, DisplayValueBlock,
    HtmlBlock, MarkdownBlock, TextBlock,
};
use super::callback::{Callback, CallbackData, decode_fields, decoding};
use super::context::AuthUser;
use super::effects::Effects;
use super::fields::FieldBuilder;
use super::layout::{
    CollapsibleBuilder, FlexBuilder, GridBuilder, RowBuilder, SectionBuilder, StackBuilder,
    TabsBuilder,
};
use super::node::{Embedded, IntoNode, Node};
use super::rule_walker::{ContentLocales, attribute_entries_of, rule_entries_of};
use super::rules::Rule;
use super::table::TableBuilder;
use super::walk::{self, Interactive};
use super::widgets::{ChartBuilder, ListBuilder, LiveRegion, Stat};

/// Payload passed to form submit handlers.
///
/// `data` is the validated form data (declared keys only) deserialized into `T`; a value
/// that does not fit `T` answers `422` on its field. The default keeps the raw map, so
/// `|ctx: FormSubmitCtx|` takes the data untyped.
///
/// ```
/// use serde::Deserialize;
/// use tbtop_admin::prelude::*;
///
/// #[derive(Deserialize)]
/// struct PostInput {
///     title: String,
/// }
///
/// let s = S::new();
/// let form = s
///     .form("post", s.text("title").required())
///     .on_submit(|ctx: FormSubmitCtx<PostInput>| async move {
///         Ok(Effects::new().notify(format!("Saved {}", ctx.data.title)))
///     });
/// ```
#[derive(Debug, Clone)]
pub struct FormSubmitCtx<T = Map<String, Value>> {
    pub data: T,
    pub user: Option<AuthUser>,
}

impl Default for FormSubmitCtx {
    fn default() -> Self {
        Self {
            data: Map::new(),
            user: None,
        }
    }
}

impl FormSubmitCtx {
    fn decode<T: DeserializeOwned>(self) -> Result<FormSubmitCtx<T>, AdminError> {
        Ok(FormSubmitCtx {
            data: decode_fields(self.data)?,
            user: self.user,
        })
    }
}

/// Form submit handler.
pub type FormSubmitFn = Callback<FormSubmitCtx, Effects>;

/// Any child inside a [`FormBuilder`], preserving field rules, disabledRanges, and live regions.
///
/// Build it with `.into()` / [`IntoFormChildren`] rather than naming variants.
#[derive(Debug, Clone)]
pub enum FormChild {
    /// A field (materialized against the form record); boxed, it is the largest child.
    Field(Box<FieldBuilder>),
    /// A live region (rendered against the form record).
    LiveRegion(LiveRegion),
    /// An action button (boxed for the same reason).
    Action(Box<ActionBuilder>),
    /// Any other node (layout containers may hold fields).
    Node(Node),
}

impl<K> From<FieldBuilder<K>> for FormChild {
    fn from(f: FieldBuilder<K>) -> Self {
        Self::Field(Box::new(f.erase()))
    }
}

impl From<LiveRegion> for FormChild {
    fn from(r: LiveRegion) -> Self {
        Self::LiveRegion(r)
    }
}

impl From<ActionBuilder> for FormChild {
    fn from(a: ActionBuilder) -> Self {
        Self::Action(Box::new(a))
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
    CollapsibleBuilder,
    FlexBuilder,
    GridBuilder,
    RowBuilder,
    SectionBuilder,
    StackBuilder,
    TabsBuilder,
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
    /// Converts into form children.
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

impl<K> IntoFormChildren for FieldBuilder<K> {
    fn into_form_children(self) -> Vec<FormChild> {
        vec![self.into()]
    }
}

impl_single_form_child!(
    CollapsibleBuilder,
    FlexBuilder,
    GridBuilder,
    RowBuilder,
    SectionBuilder,
    StackBuilder,
    TabsBuilder,
    FormChild,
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
#[must_use]
#[derive(Clone)]
pub struct FormBuilder {
    /// Form name (endpoint key).
    pub name: String,
    /// Children in document order.
    pub children: Vec<FormChild>,
    /// Initial values.
    pub record: Map<String, Value>,
    /// Submit handler.
    pub submit_handler: Option<FormSubmitFn>,
    /// Unsaved-changes guard override.
    pub unsaved_guard: Option<bool>,
    autosave: FormAutosave,
    included: bool,
}

/// A form's autosave: the page action it runs and its timing (seconds), as the
/// wire's form `autosave` option. Off while no action is set.
#[derive(Debug, Clone)]
struct FormAutosave {
    action: Option<String>,
    idle: u64,
    max: u64,
}

impl Default for FormAutosave {
    fn default() -> Self {
        Self {
            action: None,
            idle: 10,
            max: 60,
        }
    }
}

impl FormAutosave {
    fn wire(&self) -> Option<Value> {
        let action = self.action.as_ref()?;
        Some(serde_json::json!({ "action": action, "idle": self.idle, "max": self.max }))
    }
}

impl std::fmt::Debug for FormBuilder {
    // The submit handler is a closure; show the rest.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FormBuilder")
            .field("name", &self.name)
            .field("children", &self.children)
            .field("record", &self.record)
            .field("unsaved_guard", &self.unsaved_guard)
            .field("autosave", &self.autosave)
            .field("included", &self.included)
            .finish_non_exhaustive()
    }
}

impl FormBuilder {
    /// A form named `name` with the given children.
    pub fn new(name: impl Into<String>, children: impl IntoFormChildren) -> Self {
        Self {
            name: name.into(),
            children: children.into_form_children(),
            record: Map::new(),
            submit_handler: None,
            unsaved_guard: None,
            autosave: FormAutosave::default(),
            included: true,
        }
    }

    /// Appends a child (field, live region, action, or layout/display node).
    pub fn child(mut self, child: impl Into<FormChild>) -> Self {
        self.children.push(child.into());
        self
    }

    /// Appends a child in place.
    pub fn push_child(&mut self, child: impl Into<FormChild>) {
        self.children.push(child.into());
    }

    /// Sets initial values from any `serde::Serialize` struct, `Map<String, Value>`, or `json!({...})`.
    ///
    /// # Panics
    /// When `record` does not serialize to a JSON object.
    pub fn record(mut self, record: impl Serialize) -> Self {
        self.record = match serde_json::to_value(record) {
            Ok(Value::Object(map)) => map,
            Ok(other) => panic!("form record must be a JSON object, got {other}"),
            Err(err) => panic!("form record failed to serialize: {err}"),
        };
        self
    }

    /// Submit handler, run with the validated data once the form passes its rules.
    pub fn on_submit<T, Fut>(
        mut self,
        handler: impl Fn(FormSubmitCtx<T>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        T: CallbackData,
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        self.submit_handler = Some(decoding(FormSubmitCtx::decode::<T>, handler));
        self
    }

    /// Turns the unsaved-changes guard on or off for this form.
    pub fn unsaved_guard(mut self, enabled: bool) -> Self {
        self.unsaved_guard = Some(enabled);
        self
    }

    /// Saves the form in the background by running the page action `action` (a
    /// server action that needs the form, usually `.without_validation()`): 10
    /// seconds after the last change, and at least every 60 seconds while the
    /// user keeps typing ([`Self::autosave_timing`] changes both). Off by
    /// default; an empty action leaves it off for this render, e.g. once the
    /// record is published.
    ///
    /// The run is quiet: no reload, no toast, the page keeps focus and what is
    /// typed meanwhile. Of the action's effects only `set_form_data` on values
    /// no field renders (a lock version in the record) is applied. A lost
    /// connection is retried; a refusal (conflict, forbidden, validation,
    /// `halt_modal`) stops autosave with one message. Submit and form actions
    /// wait for a running autosave.
    pub fn autosave(mut self, action: impl Into<String>) -> Self {
        let action = action.into();
        self.autosave.action = (!action.is_empty()).then_some(action);
        self
    }

    /// Seconds without a change before an autosave (`idle`) and the most
    /// seconds between autosaves while the user keeps typing (`max`).
    ///
    /// # Panics
    /// When `idle` is 0 or `max` is below `idle`.
    pub fn autosave_timing(mut self, idle: u64, max: u64) -> Self {
        assert!(idle >= 1, "form autosave idle must be at least 1 second");
        assert!(
            max >= idle,
            "form autosave max must be at least its idle seconds"
        );
        self.autosave.idle = idle;
        self.autosave.max = max;
        self
    }

    /// Conditional existence: when `false`, the parent drops this form.
    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }

    /// All fields of this form, including those nested in layout containers
    /// (not repeater item fields: see [`FieldBuilder::nested_fields`]).
    #[must_use]
    pub fn all_fields(&self) -> Vec<&FieldBuilder> {
        let mut out = Vec::new();
        for child in &self.children {
            match child {
                FormChild::Field(f) => out.push(f.as_ref()),
                FormChild::Node(n) => walk::form_members(n, &mut |member| {
                    if let Interactive::Field(f) = member {
                        out.push(f.as_ref());
                    }
                }),
                FormChild::LiveRegion(_) | FormChild::Action(_) => {}
            }
        }
        out
    }

    /// The record with each field's [`FieldBuilder::default_value`] filled in where the
    /// record has no key for it: what the client starts from. A field dropped by `when(false)`
    /// seeds nothing; a repeater gets its `default` rows padded with empty rows up to
    /// `default_items`. An explicit `null` in the record stays. PHP: `RecordDefaults::apply`.
    #[must_use]
    pub fn seeded_record(&self) -> Map<String, Value> {
        let mut record = self.record.clone();
        for field in self.top_level_fields() {
            if record.contains_key(field.name()) {
                continue;
            }
            if let Some(seed) = seed_for(field) {
                record.insert(field.name().to_string(), seed);
            }
        }
        record
    }

    /// The fields the form keeps at the record's top level: layout containers are
    /// transparent, repeater rows are their own level (PHP `RecordDefaults::topLevelFields`).
    pub(crate) fn top_level_fields(&self) -> Vec<&FieldBuilder> {
        let mut out = Vec::new();
        for child in &self.children {
            match child {
                FormChild::Field(f) if f.is_included() => out.push(f.as_ref()),
                FormChild::Node(n) => included_fields(n, &mut out),
                _ => {}
            }
        }
        out
    }

    /// All live regions of this form, including those nested in layout containers.
    #[must_use]
    pub fn all_live_regions(&self) -> Vec<&LiveRegion> {
        let mut out = Vec::new();
        for child in &self.children {
            match child {
                FormChild::LiveRegion(r) => out.push(r),
                FormChild::Node(n) => walk::form_members(n, &mut |member| {
                    if let Interactive::LiveRegion(r) = member {
                        out.push(r.as_ref());
                    }
                }),
                FormChild::Field(_) | FormChild::Action(_) => {}
            }
        }
        out
    }

    /// Validation rules keyed by field path, as Laravel rule strings (see
    /// [`Self::field_rule_entries`]).
    #[must_use]
    pub fn collect_rules(&self, locales: &ContentLocales) -> Map<String, Value> {
        self.field_rule_entries(locales)
            .into_iter()
            .map(|(path, rules)| {
                let list = rules
                    .iter()
                    .map(|rule| Value::String(rule.to_rule_string()))
                    .collect();
                (path, Value::Array(list))
            })
            .collect()
    }

    /// Validation rules as `(field_path, rules)` pairs in document order (see
    /// [`rule_entries_of`]): repeater rows as `parent.*.child`, translatable fields per
    /// locale, multiple values per element.
    #[must_use]
    pub fn field_rule_entries(&self, locales: &ContentLocales) -> Vec<(String, Vec<Rule>)> {
        rule_entries_of(self.all_fields(), locales)
    }

    /// Validator `:attribute` labels of this form's fields, keyed like its rules (see
    /// [`attribute_entries_of`]).
    #[must_use]
    pub fn field_attributes(&self, locales: &ContentLocales) -> Vec<(String, String)> {
        attribute_entries_of(self.all_fields(), locales)
    }

    /// Finds a field by name (including nested layout containers and repeater items).
    #[must_use]
    pub fn find_field(&self, name: &str) -> Option<&FieldBuilder> {
        self.all_fields().into_iter().find_map(|f| {
            if f.name() == name {
                return Some(f);
            }
            f.nested_fields.iter().find(|nested| nested.name() == name)
        })
    }

    /// Finds a live region by name (including nested layout containers).
    #[must_use]
    pub fn find_live_region(&self, name: &str) -> Option<&LiveRegion> {
        self.all_live_regions().into_iter().find(|r| r.name == name)
    }
}

/// The included fields under `node`, not descending into a field (a repeater's rows) or a
/// nested form.
fn included_fields<'a>(node: &'a Node, out: &mut Vec<&'a FieldBuilder>) {
    if !node.is_included() {
        return;
    }
    match &node.interactive {
        Some(Interactive::Field(f)) => {
            if f.is_included() {
                out.push(f.as_ref());
            }
            return;
        }
        Some(Interactive::Form(_)) => return,
        _ => {}
    }
    for child in &node.children {
        included_fields(child, out);
    }
}

/// A field's seed: its default (`null` seeds nothing); for a repeater, the `default` rows
/// padded with empty rows (objects on the wire) up to `defaultItems`.
fn seed_for(field: &FieldBuilder) -> Option<Value> {
    let default = field.options.get("default").filter(|v| !v.is_null());
    if field.kind() != "repeater" {
        return default.cloned();
    }
    let mut rows: Vec<Value> = match default {
        Some(Value::Array(rows)) => rows.clone(),
        Some(Value::Object(rows)) => rows.values().cloned().collect(),
        _ => Vec::new(),
    };
    let wanted = field
        .options
        .get("defaultItems")
        .and_then(Value::as_u64)
        .map_or(0, |n| usize::try_from(n).unwrap_or(usize::MAX));
    if rows.is_empty() && wanted == 0 {
        return None;
    }
    if rows.len() < wanted {
        rows.resize(wanted, Value::Object(Map::new()));
    }
    Some(Value::Array(rows))
}

impl IntoNode for FormBuilder {
    fn into_node(self) -> Node {
        let snapshot = Interactive::Form(Box::new(self.clone()));
        // Live regions and `disabledRanges` start from what the client starts from.
        let record = self.seeded_record();
        let mut embedded = Embedded::default();
        let mut children = Vec::with_capacity(self.children.len());
        for child in self.children {
            let node = match child {
                FormChild::Field(f) => f.materialize_with_record(&record),
                FormChild::LiveRegion(r) => r.materialize_with_record(&record),
                FormChild::Action(a) => a.into_node(),
                FormChild::Node(n) => n,
            };
            children.extend(embedded.one(node));
        }
        let mut opts = Map::new();
        opts.insert("name".into(), Value::String(self.name.clone()));
        opts.insert("children".into(), Value::Array(children));
        if let Some(guard) = self.unsaved_guard {
            opts.insert("guardUnsaved".into(), Value::Bool(guard));
        }
        if let Some(autosave) = self.autosave.wire() {
            opts.insert("autosave".into(), autosave);
        }
        Node::with_parts("form", opts, Some(self.name), Map::new())
            .when(self.included)
            .with_interactive(snapshot)
            .with_embedded(embedded)
    }
}
