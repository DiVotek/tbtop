//! Field builders for the 26 wire field kinds, typed by kind marker.
//!
//! `s.<kind>(name)` returns [`FieldBuilder<K>`] with `K` a marker from [`kind`].
//! Methods every field shares live on `impl<K> FieldBuilder<K>`; kind-specific
//! methods sit on capability traits (`impl<K: HasOptions> ...`) or on the one kind
//! that has them (`impl FieldBuilder<kind::Upload>`), so calling `crop_circle()` on a
//! text field does not compile. Custom fields use the untyped
//! [`FieldBuilder<Dynamic>`](Dynamic) (the default type parameter): the shared methods
//! plus [`FieldBuilder::set`] for any wire option. Typed builders convert into it with
//! `.into()`; pages, forms, and the server only ever store the untyped form.
//!
//! ```
//! use tbtop_admin::prelude::*;
//!
//! let s = S::new();
//! let avatar = s.upload("avatar").accept("image/*").crop_circle();
//! let volume = s.slider("volume").min(0).max(11); // numeric bounds
//! let title = s.text("title").min(3); // `min:3` rule
//! let fields = fields![avatar, volume, title];
//! assert_eq!(fields[0].kind(), "upload");
//! ```
//!
//! Kind-specific methods do not exist on other kinds:
//!
//! ```compile_fail
//! use tbtop_admin::prelude::*;
//!
//! let _ = S::new().text("title").crop_circle();
//! ```

use std::future::Future;
use std::marker::PhantomData;

use serde_json::{Map, Number, Value};

use super::blocks::TextBlock;
use super::cond::Cond;
use super::node::{ColumnsSpec, IntoNode, Node};
use super::rules::{IntoRules, Rule, append_rules, cond_to_required_rule, to_constraints};
use super::walk::Interactive;
use crate::dsl::callback::from_async;
use crate::error::AdminError;

mod capabilities;
mod kinds;
mod options;
pub(crate) mod query;

pub use capabilities::{
    HasAsyncOptions, HasFiles, HasInputMode, HasMask, HasMultiple, HasNumericBounds, HasOptions,
    HasTranslatable,
};
pub use options::{
    CreatableFn, DisabledRange, DisabledRangesFn, Embed, FieldOption, OptionDisplay, OptionsLoadFn,
    OptionsQueryFn,
};

/// All 26 wire field kinds defined in `packages/contracts/structure.schema.json`.
pub const FIELD_KINDS: &[&str] = &[
    "text",
    "textarea",
    "password",
    "otp",
    "number",
    "date",
    "datetime",
    "time",
    "daterange",
    "boolean",
    "checkbox",
    "checkboxlist",
    "radio",
    "togglebuttons",
    "slider",
    "select",
    "tags",
    "colorpicker",
    "keyvalue",
    "slug",
    "upload",
    "media",
    "relation",
    "repeater",
    "richtext",
    "in",
];

/// Kind markers for [`FieldBuilder<K>`], one per wire field kind.
pub mod kind;

use kind::FieldKind;
use query::{OptionKeys, OptionRowsFn};

/// The untyped field kind: custom fields (`S::custom_field`) and the stored form of every field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dynamic;

/// Fluent builder for a field node. See the [module docs](self).
#[must_use]
pub struct FieldBuilder<K = Dynamic> {
    kind: String,
    name: String,
    pub(crate) options: Map<String, Value>,
    meta: Map<String, Value>,
    rules: Vec<Rule>,
    image_opts: Map<String, Value>,
    crop_opts: Map<String, Value>,
    included: bool,
    /// Async option search (`select`/`relation`).
    pub options_query: Option<OptionsQueryFn>,
    /// Option hydration for stored values.
    pub options_load: Option<OptionsLoadFn>,
    /// Database-backed options (`query()`), run by the options endpoints.
    pub(crate) options_rows: Option<OptionRowsFn>,
    /// Columns and cap of the database-backed options.
    pub(crate) option_keys: OptionKeys,
    /// Creatable mini-form handler.
    pub create_handler: Option<CreatableFn>,
    /// Creatable mini-form fields.
    pub create_fields: Vec<FieldBuilder>,
    /// Dynamic disabled ranges (`daterange`).
    pub disabled_ranges_fn: Option<DisabledRangesFn>,
    /// Item fields (`repeater`).
    pub nested_fields: Vec<FieldBuilder>,
    /// Per-locale rule sets of a translatable field (`rules_for_locale`), server-only.
    locale_rules: Vec<(String, Vec<Rule>)>,
    /// Opts out of the `in` rule static options imply (`allow_any_value`), server-only.
    pub(crate) any_value: bool,
    _kind: PhantomData<fn() -> K>,
}

// Manual impl: a derive would require `K: Clone`, which markers need not be.
impl<K> Clone for FieldBuilder<K> {
    fn clone(&self) -> Self {
        Self {
            kind: self.kind.clone(),
            name: self.name.clone(),
            options: self.options.clone(),
            meta: self.meta.clone(),
            rules: self.rules.clone(),
            image_opts: self.image_opts.clone(),
            crop_opts: self.crop_opts.clone(),
            included: self.included,
            options_query: self.options_query.clone(),
            options_load: self.options_load.clone(),
            options_rows: self.options_rows.clone(),
            option_keys: self.option_keys.clone(),
            create_handler: self.create_handler.clone(),
            create_fields: self.create_fields.clone(),
            disabled_ranges_fn: self.disabled_ranges_fn.clone(),
            nested_fields: self.nested_fields.clone(),
            locale_rules: self.locale_rules.clone(),
            any_value: self.any_value,
            _kind: PhantomData,
        }
    }
}

impl<K> std::fmt::Debug for FieldBuilder<K> {
    // Callbacks are not `Debug`; show the wire-facing state.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FieldBuilder")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("options", &self.options)
            .field("meta", &self.meta)
            .field("rules", &self.rules)
            .field("included", &self.included)
            .finish_non_exhaustive()
    }
}

impl<K: FieldKind> FieldBuilder<K> {
    /// A field of kind `K` named `name`.
    pub fn new(name: impl Into<String>) -> Self {
        Self::with_kind(K::WIRE, name)
    }
}

impl FieldBuilder<Dynamic> {
    /// An untyped field of any wire `kind` (custom fields registered on the client).
    pub fn custom(kind: impl Into<String>, name: impl Into<String>) -> Self {
        Self::with_kind(kind, name)
    }
}

impl<K: FieldKind> From<FieldBuilder<K>> for FieldBuilder<Dynamic> {
    fn from(f: FieldBuilder<K>) -> Self {
        f.retype()
    }
}

impl<K> FieldBuilder<K> {
    fn with_kind(kind: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            name: name.into(),
            options: Map::new(),
            meta: Map::new(),
            rules: Vec::new(),
            image_opts: Map::new(),
            crop_opts: Map::new(),
            included: true,
            options_query: None,
            options_load: None,
            options_rows: None,
            option_keys: OptionKeys::default(),
            create_handler: None,
            create_fields: Vec::new(),
            disabled_ranges_fn: None,
            nested_fields: Vec::new(),
            locale_rules: Vec::new(),
            any_value: false,
            _kind: PhantomData,
        }
    }

    fn retype<T>(self) -> FieldBuilder<T> {
        FieldBuilder {
            kind: self.kind,
            name: self.name,
            options: self.options,
            meta: self.meta,
            rules: self.rules,
            image_opts: self.image_opts,
            crop_opts: self.crop_opts,
            included: self.included,
            options_query: self.options_query,
            options_load: self.options_load,
            options_rows: self.options_rows,
            option_keys: self.option_keys,
            create_handler: self.create_handler,
            create_fields: self.create_fields,
            disabled_ranges_fn: self.disabled_ranges_fn,
            nested_fields: self.nested_fields,
            locale_rules: self.locale_rules,
            any_value: self.any_value,
            _kind: PhantomData,
        }
    }

    /// Drops the kind marker (what forms and the server store).
    pub fn erase(self) -> FieldBuilder {
        self.retype()
    }

    /// Whether the form keeps this field (`false` after [`Self::when`] with `false`).
    pub(crate) fn is_included(&self) -> bool {
        self.included
    }

    /// Wire kind (`text`, `select`, a custom kind, ...).
    #[must_use]
    pub fn kind(&self) -> &str {
        &self.kind
    }

    /// Field name (the form data key).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The same field under another form data key, everything else kept: one block's
    /// fields reused under per-row names (`block_{id}_title`) in a block editor.
    pub fn renamed(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Validation rules collected for the server.
    #[must_use]
    pub fn field_rules(&self) -> &[Rule] {
        &self.rules
    }

    /// The visible label (`label()`), if one was set.
    #[must_use]
    pub fn label_text(&self) -> Option<&str> {
        self.options.get("label").and_then(Value::as_str)
    }

    /// Whether the field stores one value per content locale (`translatable()`).
    #[must_use]
    pub fn is_translatable(&self) -> bool {
        self.flag("translatable")
    }

    /// A translatable leaf: its own value is a locale map. A container with item fields
    /// has no value of its own to translate (PHP `isTranslatableField`).
    pub(crate) fn is_translatable_leaf(&self) -> bool {
        self.is_translatable() && self.nested_fields.is_empty()
    }

    /// The rule set `rules_for_locale` gave `locale`, if any.
    #[must_use]
    pub fn locale_rules(&self, locale: &str) -> Option<&[Rule]> {
        self.locale_rules
            .iter()
            .find(|(l, _)| l == locale)
            .map(|(_, rules)| rules.as_slice())
    }

    /// The `max_files` cap of an upload, if set.
    pub(crate) fn max_files_limit(&self) -> Option<u64> {
        self.options.get("maxFiles").and_then(Value::as_u64)
    }

    /// Whether the field accepts several values (`multiple()`).
    #[must_use]
    pub fn is_multiple(&self) -> bool {
        self.flag("multiple")
    }

    fn flag(&self, key: &str) -> bool {
        self.options.get(key).and_then(Value::as_bool) == Some(true)
    }

    fn put(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.options.insert(key.into(), value.into());
        self
    }

    /// A select whose options come from the server says so on the wire (`async`): the
    /// client fetches them from the `select-options` endpoint only then.
    fn fetched_options(self) -> Self {
        if self.kind == "select" {
            self.put("async", true)
        } else {
            self
        }
    }

    fn push_rule(mut self, rule: Rule) -> Self {
        append_rules(&mut self.rules, vec![rule]);
        self
    }

    /// Visible label.
    pub fn label(self, label: impl Into<String>) -> Self {
        self.put("label", label.into())
    }

    /// Placeholder: a string, or a `{ locale: text }` map for translatable fields.
    ///
    /// # Panics
    /// When a map value is not a string.
    pub fn placeholder(self, placeholder: impl Into<Value>) -> Self {
        let v = placeholder.into();
        if let Value::Object(ref map) = v {
            assert!(
                map.values().all(Value::is_string),
                "placeholder map must have locale keys and string values"
            );
        }
        self.put("placeholder", v)
    }

    /// Help text under the input.
    pub fn helper_text(self, text: impl Into<String>) -> Self {
        self.put("helperText", text.into())
    }

    /// Tooltip next to the label.
    pub fn tooltip(self, text: impl Into<String>) -> Self {
        self.put("tooltip", text.into())
    }

    /// Initial value when the record has none.
    pub fn default_value(self, value: impl Into<Value>) -> Self {
        self.put("default", value.into())
    }

    /// Text before the input.
    pub fn prefix(self, text: impl Into<String>) -> Self {
        self.put("prefix", TextBlock::new(text).into_node().to_value())
    }

    /// Text after the input.
    pub fn suffix(self, text: impl Into<String>) -> Self {
        self.put("suffix", TextBlock::new(text).into_node().to_value())
    }

    /// Marks the field required (client hint + `required` rule).
    pub fn required(self) -> Self {
        self.put("required", true).push_rule(Rule::Required)
    }

    /// Adds the `nullable` rule.
    pub fn nullable(self) -> Self {
        self.push_rule(Rule::Nullable)
    }

    /// Adds a single [`Rule`].
    pub fn rule(mut self, rule: Rule) -> Self {
        let parsed = rule.into_rules(&self.name);
        append_rules(&mut self.rules, parsed);
        self
    }

    /// Adds typed [`Rule`]s, arrays of rules, or pipe-delimited Laravel rule strings.
    pub fn rules(mut self, rules: impl IntoRules) -> Self {
        let parsed = rules.into_rules(&self.name);
        append_rules(&mut self.rules, parsed);
        self
    }

    /// Grid column span.
    pub fn column_span(self, span: impl Into<ColumnsSpec>) -> Self {
        self.put("colSpan", span.into().to_value())
    }

    /// Grid start column.
    pub fn column_start(self, start: impl Into<ColumnsSpec>) -> Self {
        self.put("colStart", start.into().to_value())
    }

    /// Hides the field while `cond` holds.
    pub fn hidden_if(mut self, cond: Cond) -> Self {
        self.meta.insert("hiddenIf".into(), cond.into_value());
        self
    }

    /// Disables the field while `cond` holds.
    pub fn disabled_if(mut self, cond: Cond) -> Self {
        self.meta.insert("disabledIf".into(), cond.into_value());
        self
    }

    /// Requires the field while `cond` holds (client hint + matching `required_*` rule).
    pub fn required_if(mut self, cond: Cond) -> Self {
        let server_rule = cond_to_required_rule(&cond);
        append_rules(&mut self.rules, vec![server_rule]);
        self.meta.insert("requiredIf".into(), cond.into_value());
        self
    }

    /// Conditional existence: when `false`, the parent drops this field.
    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }

    /// Evaluates dynamic `disabledRanges` against a record (called by the form).
    pub(crate) fn materialize_with_record(mut self, record: &Map<String, Value>) -> Node {
        if let Some(ref f) = self.disabled_ranges_fn {
            let ranges = f(record);
            self.options.insert(
                "disabledRanges".into(),
                serde_json::to_value(ranges).expect("DisabledRange serialization is infallible"),
            );
        }
        self.into_node()
    }
}

impl FieldBuilder<Dynamic> {
    /// Sets any wire option (custom fields).
    pub fn set(self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        let key = key.into();
        self.put(&key, value)
    }

    /// Server-side options for a custom field's own picker, answered on the same
    /// `select-options/{field}` endpoint as a select: `(search, deps)` -> options.
    pub fn options_using<Fut>(
        mut self,
        f: impl Fn(String, Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<Vec<FieldOption>, AdminError>> + Send + 'static,
    {
        self.options_query = Some(from_async(move |(search, deps)| f(search, deps)));
        self.options_rows = None;
        self.fetched_options()
    }

    /// Resolves a custom field's stored value(s) to options (`{ value }` / `{ values }`).
    pub fn on_load<Fut>(
        mut self,
        f: impl Fn(Vec<Value>, Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<Vec<FieldOption>, AdminError>> + Send + 'static,
    {
        self.options_load = Some(from_async(move |(vals, deps)| f(vals, deps)));
        self
    }
}

fn put_depends_on<K>(
    builder: FieldBuilder<K>,
    fields: impl IntoIterator<Item = impl Into<String>>,
) -> FieldBuilder<K> {
    let list: Vec<Value> = fields
        .into_iter()
        .map(|f| Value::String(f.into()))
        .collect();
    builder.put("dependsOn", Value::Array(list))
}

impl<K> IntoNode for FieldBuilder<K> {
    fn into_node(mut self) -> Node {
        let snapshot: FieldBuilder = self.clone().retype();
        if !self.crop_opts.is_empty() {
            let crop = std::mem::take(&mut self.crop_opts);
            self.image_opts.insert("crop".into(), Value::Object(crop));
        }
        if !self.image_opts.is_empty() {
            let image = std::mem::take(&mut self.image_opts);
            self.options.insert("image".into(), Value::Object(image));
        }
        let constraints = to_constraints(&self.rules);
        if !constraints.is_empty() {
            self.options
                .insert("constraints".into(), Value::Object(constraints));
        }
        Node::with_parts(self.kind, self.options, Some(self.name), self.meta)
            .when(self.included)
            .with_interactive(Interactive::Field(Box::new(snapshot)))
    }
}

/// Whole floats serialize as JSON integers (`2`, not `2.0`), like PHP's `json_encode`.
pub(crate) fn num_value(v: f64) -> Value {
    // `f64`'s `Display` prints whole numbers without a fraction, and `Number`
    // parses such text as an integer; non-finite input has no JSON form.
    v.to_string()
        .parse::<Number>()
        .map_or(Value::Null, Value::Number)
}
