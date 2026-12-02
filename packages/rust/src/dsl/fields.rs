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
use std::sync::Arc;

use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Number, Value};

use crate::error::AdminError;

use super::blocks::TextBlock;
use super::callback::{Callback, from_async, from_sync};
use super::cond::Cond;
use super::enums::{ImageFormat, InputMode, Visibility};
use super::node::{ColumnsSpec, IntoNode, Node, serialize_detached};
use super::rules::{IntoRules, Rule, append_rules, cond_to_required_rule, to_constraints};
use super::walk::Interactive;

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
pub mod kind {
    /// A typed field kind with a fixed wire name.
    pub trait FieldKind {
        /// The wire `kind` this marker emits.
        const WIRE: &'static str;
    }

    macro_rules! kinds {
        ($($(#[$doc:meta])* $name:ident => $wire:literal),+ $(,)?) => {
            $(
                $(#[$doc])*
                #[derive(Debug, Clone, Copy, PartialEq, Eq)]
                pub struct $name;

                impl FieldKind for $name {
                    const WIRE: &'static str = $wire;
                }
            )+
        };
    }

    kinds! {
        /// `text`
        Text => "text",
        /// `textarea`
        Textarea => "textarea",
        /// `password`
        Password => "password",
        /// `otp`
        Otp => "otp",
        /// `number`
        Number => "number",
        /// `date`
        Date => "date",
        /// `datetime`
        DateTime => "datetime",
        /// `time`
        Time => "time",
        /// `daterange`
        DateRange => "daterange",
        /// `boolean`
        Boolean => "boolean",
        /// `checkbox`
        Checkbox => "checkbox",
        /// `checkboxlist`
        CheckboxList => "checkboxlist",
        /// `radio`
        Radio => "radio",
        /// `togglebuttons`
        ToggleButtons => "togglebuttons",
        /// `slider`
        Slider => "slider",
        /// `select`
        Select => "select",
        /// `tags`
        Tags => "tags",
        /// `colorpicker`
        ColorPicker => "colorpicker",
        /// `keyvalue`
        KeyValue => "keyvalue",
        /// `slug`
        Slug => "slug",
        /// `upload`
        Upload => "upload",
        /// `media`
        Media => "media",
        /// `relation`
        Relation => "relation",
        /// `repeater`
        Repeater => "repeater",
        /// `richtext`
        Richtext => "richtext",
        /// `in` (filter bars only)
        InFilter => "in",
    }
}

use kind::FieldKind;

/// The untyped field kind: custom fields (`S::custom_field`) and the stored form of every field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dynamic;

macro_rules! capability {
    ($(#[$doc:meta])* $trait:ident: $($kind:ident),+) => {
        $(#[$doc])*
        pub trait $trait: FieldKind {}
        $(impl $trait for kind::$kind {})+
    };
}

capability!(
    /// Kinds with a static option list (`options`, `boolean_options`, `inline`).
    HasOptions: Select, Radio, CheckboxList, ToggleButtons, InFilter
);
capability!(
    /// Kinds with async search, hydration, and a creatable mini-form.
    HasAsyncOptions: Select, Relation
);
capability!(
    /// Kinds whose `min`/`max`/`step` are numeric input bounds.
    HasNumericBounds: Number, Slider
);
capability!(
    /// Kinds accepting several values (`multiple`).
    HasMultiple: Select, ToggleButtons, Relation, Upload, Media
);
capability!(
    /// Kinds storing per-locale values (`translatable`).
    HasTranslatable: Text, Textarea, Richtext, Slug
);
capability!(
    /// Kinds with an input mask (`mask`).
    HasMask: Text, Otp
);
capability!(
    /// Kinds with a virtual keyboard hint (`input_mode`).
    HasInputMode: Text, Number
);
capability!(
    /// Kinds holding files (`accept`, `max_files`).
    HasFiles: Upload, Media
);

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
/// Creatable mini-form handler: submitted data -> the created option.
pub type CreatableFn = Callback<Map<String, Value>, Value>;
/// Disabled ranges for a record or dependency map. Synchronous because it also
/// runs while the page renders.
pub type DisabledRangesFn = Arc<dyn Fn(&Map<String, Value>) -> Vec<DisabledRange> + Send + Sync>;

/// Fluent builder for a field node. See the [module docs](self).
#[must_use]
pub struct FieldBuilder<K = Dynamic> {
    kind: String,
    name: String,
    options: Map<String, Value>,
    meta: Map<String, Value>,
    rules: Vec<Rule>,
    image_opts: Map<String, Value>,
    crop_opts: Map<String, Value>,
    included: bool,
    /// Async option search (`select`/`relation`).
    pub options_query: Option<OptionsQueryFn>,
    /// Option hydration for stored values.
    pub options_load: Option<OptionsLoadFn>,
    /// Creatable mini-form handler.
    pub create_handler: Option<CreatableFn>,
    /// Creatable mini-form fields.
    pub create_fields: Vec<FieldBuilder>,
    /// Dynamic disabled ranges (`daterange`).
    pub disabled_ranges_fn: Option<DisabledRangesFn>,
    /// Item fields (`repeater`).
    pub nested_fields: Vec<FieldBuilder>,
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
            create_handler: self.create_handler.clone(),
            create_fields: self.create_fields.clone(),
            disabled_ranges_fn: self.disabled_ranges_fn.clone(),
            nested_fields: self.nested_fields.clone(),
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
            create_handler: None,
            create_fields: Vec::new(),
            disabled_ranges_fn: None,
            nested_fields: Vec::new(),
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
            create_handler: self.create_handler,
            create_fields: self.create_fields,
            disabled_ranges_fn: self.disabled_ranges_fn,
            nested_fields: self.nested_fields,
            _kind: PhantomData,
        }
    }

    /// Drops the kind marker (what forms and the server store).
    pub fn erase(self) -> FieldBuilder {
        self.retype()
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

    /// Validation rules collected for the server.
    #[must_use]
    pub fn field_rules(&self) -> &[Rule] {
        &self.rules
    }

    fn put(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.options.insert(key.into(), value.into());
        self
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
}

impl<K: HasOptions> FieldBuilder<K> {
    /// Static option list.
    pub fn options(self, items: impl IntoIterator<Item = FieldOption>) -> Self {
        let list: Vec<FieldOption> = items.into_iter().collect();
        self.put(
            "options",
            serde_json::to_value(list).expect("FieldOption serialization is infallible"),
        )
    }

    /// `Yes` (`1`) / `No` (`0`) options.
    pub fn boolean_options(self) -> Self {
        self.options([FieldOption::new("1", "Yes"), FieldOption::new("0", "No")])
    }

    /// Lays options out in a row.
    pub fn inline(self) -> Self {
        self.put("inline", true)
    }
}

impl<K: HasAsyncOptions> FieldBuilder<K> {
    /// Filters options as the user types.
    pub fn searchable(self) -> Self {
        self.put("searchable", true)
    }

    /// Re-queries options when these fields change (passed as `deps`).
    pub fn depends_on(self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        put_depends_on(self, fields)
    }

    /// Synchronous option search: `(search, deps)` -> options.
    pub fn query(
        mut self,
        f: impl Fn(&str, &Map<String, Value>) -> Vec<FieldOption> + Send + Sync + 'static,
    ) -> Self {
        self.options_query = Some(from_sync(move |(search, deps): (String, _)| {
            f(&search, &deps)
        }));
        self
    }

    /// Async option search: `(search, deps)` -> options.
    pub fn query_async<Fut>(
        mut self,
        f: impl Fn(String, Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<Vec<FieldOption>, AdminError>> + Send + 'static,
    {
        self.options_query = Some(from_async(move |(search, deps)| f(search, deps)));
        self
    }

    /// Hydrates the label(s) of stored value(s) (`{ value }` / `{ values }` requests).
    pub fn on_load(
        mut self,
        f: impl Fn(&[Value], &Map<String, Value>) -> Vec<FieldOption> + Send + Sync + 'static,
    ) -> Self {
        self.options_load = Some(from_sync(move |(vals, deps): (Vec<Value>, _)| {
            f(&vals, &deps)
        }));
        self
    }

    /// Async variant of [`FieldBuilder::on_load`].
    pub fn on_load_async<Fut>(
        mut self,
        f: impl Fn(Vec<Value>, Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<Vec<FieldOption>, AdminError>> + Send + 'static,
    {
        self.options_load = Some(from_async(move |(vals, deps)| f(vals, deps)));
        self
    }

    /// Adds a "create" mini-form whose synchronous handler returns the new option.
    pub fn creatable(
        self,
        fields: impl IntoIterator<Item = impl Into<FieldBuilder>>,
        handler: impl Fn(&Map<String, Value>) -> Value + Send + Sync + 'static,
    ) -> Self {
        self.creatable_with(
            fields,
            from_sync(move |data: Map<String, Value>| handler(&data)),
        )
    }

    /// Async variant of [`FieldBuilder::creatable`].
    pub fn creatable_async<Fut>(
        self,
        fields: impl IntoIterator<Item = impl Into<FieldBuilder>>,
        handler: impl Fn(Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<Value, AdminError>> + Send + 'static,
    {
        self.creatable_with(fields, from_async(handler))
    }

    fn creatable_with(
        mut self,
        fields: impl IntoIterator<Item = impl Into<FieldBuilder>>,
        handler: CreatableFn,
    ) -> Self {
        let collected: Vec<FieldBuilder> = fields.into_iter().map(Into::into).collect();
        assert!(
            collected.iter().all(|f| f.name != "deps"),
            "creatable mini-form field cannot be named \"deps\""
        );
        let mut create = Map::new();
        create.insert(
            "fields".into(),
            Value::Array(serialize_detached(collected.clone())),
        );
        self.options.insert("create".into(), Value::Object(create));
        self.create_fields = collected;
        self.create_handler = Some(handler);
        self
    }
}

impl<K: HasNumericBounds> FieldBuilder<K> {
    /// Lowest accepted value.
    pub fn min(self, n: impl Into<f64>) -> Self {
        self.put("min", num_value(n.into()))
    }

    /// Highest accepted value.
    pub fn max(self, n: impl Into<f64>) -> Self {
        self.put("max", num_value(n.into()))
    }

    /// Increment between values.
    pub fn step(self, step: impl Into<f64>) -> Self {
        self.put("step", num_value(step.into()))
    }
}

/// `min`/`max` on text-like kinds are length rules (`min:N`, `max:N`).
macro_rules! length_rules {
    ($($kind:ident),+) => {
        $(
            impl FieldBuilder<kind::$kind> {
                /// Minimum length (`min:N` rule).
                pub fn min(self, n: impl Into<f64>) -> Self {
                    self.rule(Rule::Min(n.into()))
                }

                /// Maximum length (`max:N` rule).
                pub fn max(self, n: impl Into<f64>) -> Self {
                    self.rule(Rule::Max(n.into()))
                }
            }
        )+
    };
}

length_rules!(Text, Textarea, Password);

impl<K: HasMultiple> FieldBuilder<K> {
    /// Accepts several values.
    pub fn multiple(self) -> Self {
        self.put("multiple", true)
    }
}

impl<K: HasTranslatable> FieldBuilder<K> {
    /// Stores one value per content locale.
    pub fn translatable(self) -> Self {
        self.put("translatable", true)
    }
}

impl<K: HasMask> FieldBuilder<K> {
    /// Input mask (`999-999`, ...).
    pub fn mask(self, mask: impl Into<String>) -> Self {
        self.put("mask", mask.into())
    }
}

impl<K: HasInputMode> FieldBuilder<K> {
    /// Mobile virtual keyboard hint.
    pub fn input_mode(self, mode: InputMode) -> Self {
        self.put("inputMode", mode.as_str())
    }
}

impl<K: HasFiles> FieldBuilder<K> {
    /// Accepted MIME types / extensions (`image/*,.pdf`).
    pub fn accept(self, accept: impl Into<String>) -> Self {
        self.put("accept", accept.into())
    }

    /// Maximum number of files.
    pub fn max_files(self, count: u64) -> Self {
        self.put("maxFiles", count)
    }
}

impl FieldBuilder<kind::Text> {
    /// Adds the `email` rule.
    pub fn email(self) -> Self {
        self.rule(Rule::Email)
    }

    /// Adds the `url` rule.
    pub fn url(self) -> Self {
        self.rule(Rule::Url)
    }
}

impl FieldBuilder<kind::Number> {
    /// Adds the `integer` rule.
    pub fn integer(self) -> Self {
        self.rule(Rule::Integer)
    }

    /// Adds the `numeric` rule.
    pub fn numeric(self) -> Self {
        self.rule(Rule::Numeric)
    }
}

impl FieldBuilder<kind::Otp> {
    /// Number of cells.
    pub fn length(self, length: u8) -> Self {
        self.put("length", length)
    }
}

impl FieldBuilder<kind::Time> {
    /// Minute increment.
    pub fn minute_step(self, step: u32) -> Self {
        self.put("minuteStep", step)
    }

    /// Shows seconds.
    pub fn seconds(self) -> Self {
        self.put("seconds", true)
    }

    /// Second increment.
    pub fn second_step(self, step: u32) -> Self {
        self.put("secondStep", step)
    }
}

impl FieldBuilder<kind::DateRange> {
    /// Re-fetches disabled ranges when these fields change.
    pub fn depends_on(self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        put_depends_on(self, fields)
    }

    /// Disabled ranges computed from the record (render) or the dependencies (endpoint).
    pub fn disabled_ranges(
        mut self,
        f: impl Fn(&Map<String, Value>) -> Vec<DisabledRange> + Send + Sync + 'static,
    ) -> Self {
        self.disabled_ranges_fn = Some(Arc::new(f));
        self
    }
}

impl FieldBuilder<kind::Slug> {
    /// Field the slug is generated from.
    pub fn from_field(self, field: impl Into<String>) -> Self {
        self.put("fromField", field.into())
    }
}

impl FieldBuilder<kind::Upload> {
    /// Storage disk.
    pub fn disk(self, disk: impl Into<String>) -> Self {
        self.put("disk", disk.into())
    }

    /// Directory on the disk.
    pub fn directory(self, dir: impl Into<String>) -> Self {
        self.put("directory", dir.into())
    }

    /// Stored file visibility.
    pub fn visibility(self, visibility: Visibility) -> Self {
        self.put("visibility", visibility.as_str())
    }

    /// Maximum size per file, in bytes.
    pub fn max_size(self, bytes: u64) -> Self {
        self.put("maxSize", bytes)
    }

    /// Lets the user reorder files.
    pub fn reorderable(self) -> Self {
        self.put("reorderable", true)
    }

    /// Converts uploaded images to `format`.
    pub fn convert_to(mut self, format: ImageFormat) -> Self {
        self.image_opts
            .insert("convertTo".into(), format.as_str().into());
        self
    }

    /// Image encoding quality.
    ///
    /// # Panics
    /// When `quality` exceeds 100.
    pub fn quality(mut self, quality: u8) -> Self {
        assert!(quality <= 100, "image quality must be within 0..=100");
        self.image_opts.insert("quality".into(), quality.into());
        self
    }

    /// Crop aspect ratios offered to the user (`16:9`, `1:1`, ...).
    pub fn crop_aspects(mut self, aspects: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let list: Vec<Value> = aspects
            .into_iter()
            .map(|s| Value::String(s.into()))
            .collect();
        self.crop_opts.insert("aspects".into(), Value::Array(list));
        self
    }

    /// Round crop.
    pub fn crop_circle(mut self) -> Self {
        self.crop_opts.insert("shape".into(), "round".into());
        self
    }
}

impl FieldBuilder<kind::Relation> {
    /// Record attribute shown as the option label.
    pub fn label_key(self, key: impl Into<String>) -> Self {
        self.put("labelKey", key.into())
    }
}

impl FieldBuilder<kind::Repeater> {
    /// Minimum item count.
    pub fn min_items(self, n: u64) -> Self {
        self.put("minItems", n)
    }

    /// Maximum item count.
    pub fn max_items(self, n: u64) -> Self {
        self.put("maxItems", n)
    }

    /// Items shown for a new record.
    pub fn default_items(self, n: u64) -> Self {
        self.put("defaultItems", n)
    }

    /// Lets items collapse.
    pub fn collapsible(self) -> Self {
        self.put("collapsible", true)
    }

    /// Item field whose value labels a collapsed item.
    pub fn summary(self, field: impl Into<String>) -> Self {
        self.put("summary", field.into())
    }

    /// Fields of each item (validated as `name.*.field`).
    pub fn fields(mut self, fields: impl IntoIterator<Item = impl Into<FieldBuilder>>) -> Self {
        let list: Vec<FieldBuilder> = fields.into_iter().map(Into::into).collect();
        self.nested_fields.clone_from(&list);
        self.put("fields", Value::Array(serialize_detached(list)))
    }
}

impl FieldBuilder<kind::Richtext> {
    /// Blocks the editor can embed.
    pub fn embeds(self, embeds: impl IntoIterator<Item = Embed>) -> Self {
        let list: Vec<Embed> = embeds.into_iter().collect();
        self.put(
            "embeds",
            serde_json::to_value(list).expect("Embed serialization is infallible"),
        )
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
