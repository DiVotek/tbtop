//! Zero-cost phantom-typed field builders (`Field<K>`).
//!
//! Each `s.<kind>(name)` returns `Field<KindMarker>`, exposing shared field
//! methods (`label`, `required`, `rules`, `hidden_if`, ...) on every field while
//! restricting kind-specific methods (`crop_circle`, `embeds`, `creatable`,
//! `from_field`, `minute_step`, ...) to the field kinds that actually support them.
//!
//! All `Field<K>` convert transparently into [`FieldBuilder`], [`FormChild`], and [`Node`].

use std::future::Future;
use std::marker::PhantomData;

use serde_json::{Map, Value};

use super::cond::Cond;
use super::fields::{DisabledRange, Embed, FieldBuilder, FieldOption};
use super::form::{FormChild, IntoFormChildren};
use super::node::{ColumnsSpec, IntoNode, IntoNodes, Node};
use super::rules::{IntoRuleStrings, Rule};

/// Marker types for each of the 26 Tabletop wire field kinds.
pub mod kind {
    #[derive(Debug, Clone, Copy)]
    pub struct Text;
    #[derive(Debug, Clone, Copy)]
    pub struct Textarea;
    #[derive(Debug, Clone, Copy)]
    pub struct Password;
    #[derive(Debug, Clone, Copy)]
    pub struct Otp;
    #[derive(Debug, Clone, Copy)]
    pub struct Number;
    #[derive(Debug, Clone, Copy)]
    pub struct Date;
    #[derive(Debug, Clone, Copy)]
    pub struct DateTime;
    #[derive(Debug, Clone, Copy)]
    pub struct Time;
    #[derive(Debug, Clone, Copy)]
    pub struct DateRange;
    #[derive(Debug, Clone, Copy)]
    pub struct Boolean;
    #[derive(Debug, Clone, Copy)]
    pub struct Checkbox;
    #[derive(Debug, Clone, Copy)]
    pub struct CheckboxList;
    #[derive(Debug, Clone, Copy)]
    pub struct Radio;
    #[derive(Debug, Clone, Copy)]
    pub struct ToggleButtons;
    #[derive(Debug, Clone, Copy)]
    pub struct Slider;
    #[derive(Debug, Clone, Copy)]
    pub struct Select;
    #[derive(Debug, Clone, Copy)]
    pub struct Tags;
    #[derive(Debug, Clone, Copy)]
    pub struct ColorPicker;
    #[derive(Debug, Clone, Copy)]
    pub struct KeyValue;
    #[derive(Debug, Clone, Copy)]
    pub struct Slug;
    #[derive(Debug, Clone, Copy)]
    pub struct Upload;
    #[derive(Debug, Clone, Copy)]
    pub struct Media;
    #[derive(Debug, Clone, Copy)]
    pub struct Relation;
    #[derive(Debug, Clone, Copy)]
    pub struct Repeater;
    #[derive(Debug, Clone, Copy)]
    pub struct Richtext;
    #[derive(Debug, Clone, Copy)]
    pub struct InFilter;
    #[derive(Debug, Clone, Copy)]
    pub struct Custom;
}

/// Marker trait for field kinds that support a static option list.
pub trait HasOptions {}
impl HasOptions for kind::Select {}
impl HasOptions for kind::Radio {}
impl HasOptions for kind::CheckboxList {}
impl HasOptions for kind::ToggleButtons {}
impl HasOptions for kind::InFilter {}

/// Marker trait for field kinds that support async search, hydration, and creatable mini-forms.
pub trait HasAsyncOptions {}
impl HasAsyncOptions for kind::Select {}
impl HasAsyncOptions for kind::Relation {}

/// Marker trait for field kinds that support numeric `min`/`max`/`step`.
pub trait HasNumericBounds {}
impl HasNumericBounds for kind::Number {}
impl HasNumericBounds for kind::Slider {}

/// Marker trait for field kinds that support `multiple()`.
pub trait HasMultiple {}
impl HasMultiple for kind::Select {}
impl HasMultiple for kind::ToggleButtons {}
impl HasMultiple for kind::Relation {}
impl HasMultiple for kind::Upload {}
impl HasMultiple for kind::Media {}

/// Marker trait for field kinds that support `translatable()`.
pub trait HasTranslatable {}
impl HasTranslatable for kind::Text {}
impl HasTranslatable for kind::Textarea {}
impl HasTranslatable for kind::Richtext {}
impl HasTranslatable for kind::Slug {}

/// Zero-cost phantom-typed wrapper around [`FieldBuilder`].
#[derive(Debug, Clone)]
pub struct Field<K> {
    inner: FieldBuilder,
    _kind: PhantomData<K>,
}

impl<K> Field<K> {
    pub fn from_builder(inner: FieldBuilder) -> Self {
        Self {
            inner,
            _kind: PhantomData,
        }
    }

    pub fn into_builder(self) -> FieldBuilder {
        self.inner
    }

    pub fn name(&self) -> &str {
        &self.inner.name
    }

    pub fn kind(&self) -> &str {
        &self.inner.kind
    }

    pub fn set(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.inner = self.inner.set(key, value);
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.inner = self.inner.label(label);
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<Value>) -> Self {
        self.inner = self.inner.placeholder(placeholder);
        self
    }

    pub fn helper_text(mut self, text: impl Into<String>) -> Self {
        self.inner = self.inner.helper_text(text);
        self
    }

    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.inner = self.inner.tooltip(text);
        self
    }

    pub fn default_value(mut self, value: impl Into<Value>) -> Self {
        self.inner = self.inner.default_value(value);
        self
    }

    pub fn prefix(mut self, text: impl Into<String>) -> Self {
        self.inner = self.inner.prefix(text);
        self
    }

    pub fn suffix(mut self, text: impl Into<String>) -> Self {
        self.inner = self.inner.suffix(text);
        self
    }

    pub fn required(mut self) -> Self {
        self.inner = self.inner.required();
        self
    }

    pub fn nullable(mut self) -> Self {
        self.inner = self.inner.nullable();
        self
    }

    pub fn rule(mut self, rule: Rule) -> Self {
        self.inner = self.inner.rule(rule);
        self
    }

    pub fn rules(mut self, rules: impl IntoRuleStrings) -> Self {
        self.inner = self.inner.rules(rules);
        self
    }

    pub fn column_span(mut self, span: impl Into<ColumnsSpec>) -> Self {
        self.inner = self.inner.column_span(span);
        self
    }

    pub fn column_start(mut self, start: impl Into<ColumnsSpec>) -> Self {
        self.inner = self.inner.column_start(start);
        self
    }

    pub fn hidden_if(mut self, cond: Cond) -> Self {
        self.inner = self.inner.hidden_if(cond);
        self
    }

    pub fn disabled_if(mut self, cond: Cond) -> Self {
        self.inner = self.inner.disabled_if(cond);
        self
    }

    pub fn required_if(mut self, cond: Cond) -> Self {
        self.inner = self.inner.required_if(cond);
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.inner = self.inner.when(cond);
        self
    }
}

// --- Shared trait-gated capabilities ---

impl<K: HasOptions> Field<K> {
    pub fn options(mut self, items: impl IntoIterator<Item = FieldOption>) -> Self {
        self.inner = self.inner.options(items);
        self
    }

    pub fn boolean_options(mut self) -> Self {
        self.inner = self.inner.boolean_options();
        self
    }

    pub fn inline(mut self) -> Self {
        self.inner = self.inner.inline();
        self
    }
}

impl<K: HasAsyncOptions> Field<K> {
    pub fn searchable(mut self) -> Self {
        self.inner = self.inner.searchable();
        self
    }

    pub fn depends_on(mut self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.inner = self.inner.depends_on(fields);
        self
    }

    pub fn query(
        mut self,
        f: impl Fn(&str, &Map<String, Value>) -> Vec<FieldOption> + Send + Sync + 'static,
    ) -> Self {
        self.inner = self.inner.query(f);
        self
    }

    pub fn query_async<Fut>(
        mut self,
        f: impl Fn(String, Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Vec<FieldOption>> + Send + 'static,
    {
        self.inner = self.inner.query_async(f);
        self
    }

    pub fn on_load(
        mut self,
        f: impl Fn(&[Value], &Map<String, Value>) -> Vec<FieldOption> + Send + Sync + 'static,
    ) -> Self {
        self.inner = self.inner.on_load(f);
        self
    }

    pub fn on_load_async<Fut>(
        mut self,
        f: impl Fn(Vec<Value>, Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Vec<FieldOption>> + Send + 'static,
    {
        self.inner = self.inner.on_load_async(f);
        self
    }

    pub fn creatable(
        mut self,
        fields: impl IntoIterator<Item = impl Into<FieldBuilder>>,
        handler: impl Fn(&Map<String, Value>) -> Value + Send + Sync + 'static,
    ) -> Self {
        self.inner = self.inner.creatable(fields, handler);
        self
    }

    pub fn creatable_async<Fut>(
        mut self,
        fields: impl IntoIterator<Item = impl Into<FieldBuilder>>,
        handler: impl Fn(Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Value> + Send + 'static,
    {
        self.inner = self.inner.creatable_async(fields, handler);
        self
    }
}

impl<K: HasNumericBounds> Field<K> {
    pub fn min(mut self, n: impl Into<f64>) -> Self {
        self.inner = self.inner.min(n);
        self
    }

    pub fn max(mut self, n: impl Into<f64>) -> Self {
        self.inner = self.inner.max(n);
        self
    }

    pub fn step(mut self, step: impl Into<f64>) -> Self {
        self.inner = self.inner.step(step);
        self
    }
}

impl<K: HasMultiple> Field<K> {
    pub fn multiple(mut self) -> Self {
        self.inner = self.inner.multiple();
        self
    }
}

impl<K: HasTranslatable> Field<K> {
    pub fn translatable(mut self) -> Self {
        self.inner = self.inner.translatable();
        self
    }
}

// --- Kind-specific methods ---

impl Field<kind::Text> {
    pub fn email(mut self) -> Self {
        self.inner = self.inner.email();
        self
    }

    pub fn url(mut self) -> Self {
        self.inner = self.inner.url();
        self
    }

    pub fn min(mut self, n: impl Into<f64>) -> Self {
        self.inner = self.inner.min(n);
        self
    }

    pub fn max(mut self, n: impl Into<f64>) -> Self {
        self.inner = self.inner.max(n);
        self
    }

    pub fn mask(mut self, mask: impl Into<String>) -> Self {
        self.inner = self.inner.mask(mask);
        self
    }

    pub fn input_mode(mut self, mode: impl Into<String>) -> Self {
        let m = mode.into();
        self.inner = self.inner.input_mode(&m);
        self
    }
}

impl Field<kind::Textarea> {
    pub fn min(mut self, n: impl Into<f64>) -> Self {
        self.inner = self.inner.min(n);
        self
    }

    pub fn max(mut self, n: impl Into<f64>) -> Self {
        self.inner = self.inner.max(n);
        self
    }
}

impl Field<kind::Password> {
    pub fn min(mut self, n: impl Into<f64>) -> Self {
        self.inner = self.inner.min(n);
        self
    }

    pub fn max(mut self, n: impl Into<f64>) -> Self {
        self.inner = self.inner.max(n);
        self
    }
}

impl Field<kind::Otp> {
    pub fn length(mut self, length: usize) -> Self {
        self.inner = self.inner.length(length);
        self
    }

    pub fn mask(mut self, mask: impl Into<String>) -> Self {
        self.inner = self.inner.mask(mask);
        self
    }
}

impl Field<kind::Number> {
    pub fn integer(mut self) -> Self {
        self.inner = self.inner.integer();
        self
    }

    pub fn numeric(mut self) -> Self {
        self.inner = self.inner.numeric();
        self
    }

    pub fn input_mode(mut self, mode: impl Into<String>) -> Self {
        let m = mode.into();
        self.inner = self.inner.input_mode(&m);
        self
    }
}

impl Field<kind::Time> {
    pub fn minute_step(mut self, step: u32) -> Self {
        self.inner = self.inner.minute_step(step);
        self
    }

    pub fn seconds(mut self) -> Self {
        self.inner = self.inner.seconds();
        self
    }

    pub fn second_step(mut self, step: u32) -> Self {
        self.inner = self.inner.second_step(step);
        self
    }
}

impl Field<kind::DateRange> {
    pub fn depends_on(mut self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.inner = self.inner.depends_on(fields);
        self
    }

    pub fn disabled_ranges(
        mut self,
        f: impl Fn(&Map<String, Value>) -> Vec<DisabledRange> + Send + Sync + 'static,
    ) -> Self {
        self.inner = self.inner.disabled_ranges(f);
        self
    }
}

impl Field<kind::Slug> {
    pub fn from_field(mut self, field: impl Into<String>) -> Self {
        self.inner = self.inner.from_field(field);
        self
    }
}

impl Field<kind::Upload> {
    pub fn disk(mut self, disk: impl Into<String>) -> Self {
        self.inner = self.inner.disk(disk);
        self
    }

    pub fn directory(mut self, dir: impl Into<String>) -> Self {
        self.inner = self.inner.directory(dir);
        self
    }

    pub fn visibility(mut self, visibility: impl Into<String>) -> Self {
        self.inner = self.inner.visibility(visibility);
        self
    }

    pub fn accept(mut self, accept: impl Into<String>) -> Self {
        self.inner = self.inner.accept(accept);
        self
    }

    pub fn max_size(mut self, bytes: u64) -> Self {
        self.inner = self.inner.max_size(bytes);
        self
    }

    pub fn max_files(mut self, count: u64) -> Self {
        self.inner = self.inner.max_files(count);
        self
    }

    pub fn reorderable(mut self) -> Self {
        self.inner = self.inner.reorderable();
        self
    }

    pub fn convert_to(mut self, format: impl Into<String>) -> Self {
        self.inner = self.inner.convert_to(format);
        self
    }

    pub fn quality(mut self, quality: u8) -> Self {
        self.inner = self.inner.quality(quality);
        self
    }

    pub fn crop_aspects(mut self, aspects: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.inner = self.inner.crop_aspects(aspects);
        self
    }

    pub fn crop_circle(mut self) -> Self {
        self.inner = self.inner.crop_circle();
        self
    }
}

impl Field<kind::Media> {
    pub fn accept(mut self, accept: impl Into<String>) -> Self {
        self.inner = self.inner.accept(accept);
        self
    }

    pub fn max_files(mut self, count: u64) -> Self {
        self.inner = self.inner.max_files(count);
        self
    }
}

impl Field<kind::Relation> {
    pub fn label_key(mut self, key: impl Into<String>) -> Self {
        self.inner = self.inner.label_key(key);
        self
    }
}

impl Field<kind::Repeater> {
    pub fn min_items(mut self, n: u64) -> Self {
        self.inner = self.inner.min_items(n);
        self
    }

    pub fn max_items(mut self, n: u64) -> Self {
        self.inner = self.inner.max_items(n);
        self
    }

    pub fn default_items(mut self, n: u64) -> Self {
        self.inner = self.inner.default_items(n);
        self
    }

    pub fn collapsible(mut self) -> Self {
        self.inner = self.inner.collapsible();
        self
    }

    pub fn summary(mut self, field: impl Into<String>) -> Self {
        self.inner = self.inner.summary(field);
        self
    }

    pub fn fields(mut self, fields: impl IntoIterator<Item = impl Into<FieldBuilder>>) -> Self {
        self.inner = self.inner.fields(fields);
        self
    }
}

impl Field<kind::Richtext> {
    pub fn embeds(mut self, embeds: impl IntoIterator<Item = Embed>) -> Self {
        self.inner = self.inner.embeds(embeds);
        self
    }
}

// --- Transparent conversions ---

impl<K> From<Field<K>> for FieldBuilder {
    fn from(f: Field<K>) -> Self {
        f.inner
    }
}

impl<K> From<Field<K>> for FormChild {
    fn from(f: Field<K>) -> Self {
        FormChild::Field(f.inner)
    }
}

impl<K> IntoNode for Field<K> {
    fn into_node(self) -> Node {
        self.inner.into_node()
    }
}

impl<K> IntoNodes for Field<K> {
    fn into_nodes(self) -> Vec<Node> {
        vec![self.inner.into_node()]
    }
}

impl<K> IntoFormChildren for Field<K> {
    fn into_form_children(self) -> Vec<FormChild> {
        vec![FormChild::Field(self.inner)]
    }
}
