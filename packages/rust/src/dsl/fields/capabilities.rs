//! Methods shared by the kinds of one capability (`impl<K: HasOptions> ...`).

use std::future::Future;

use serde_json::{Map, Value};

use crate::error::AdminError;

use crate::dsl::callback::{CallbackData, decode_fields, decoding, from_async};
use crate::dsl::enums::{InputMode, WhenParentEmpty};
use crate::dsl::node::serialize_detached;
use crate::dsl::rules::{IntoRules, Rule};

use super::kind::{self, FieldKind};
use super::{CreatableFn, FieldBuilder, FieldOption, num_value, put_depends_on};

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
    /// Kinds holding files (`max_files`). `accept` is per kind: a string on `Upload`, a
    /// list on `Media`.
    HasFiles: Upload, Media
);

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

    /// Drops the `in` rule static options imply, for values the list does not hold (a
    /// legacy value on old records, options narrowed per user).
    pub fn allow_any_value(mut self) -> Self {
        self.any_value = true;
        self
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

    /// What the field does while a [`depends_on`](Self::depends_on) parent is empty
    /// (default [`WhenParentEmpty::Disabled`]).
    pub fn when_parent_empty(self, mode: WhenParentEmpty) -> Self {
        self.put("whenParentEmpty", mode.as_str())
    }

    /// Options from a closure: `(search, deps)` -> options, for a source that is not a
    /// database query (an API, a config list, an enum). Applying `search` and capping the
    /// result count are the closure's job. Stored values resolve through
    /// [`on_load`](Self::on_load), else through this closure's unfiltered list.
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

    /// Resolves stored value(s) to options (`{ value }` / `{ values }` requests) for
    /// [`options_using`](Self::options_using): `(values, deps)` -> options.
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

    /// Adds a "create" mini-form. Its fields' rules validate the submission, which
    /// deserializes into `T` (a mismatch is a `422` on the field); the handler returns the
    /// new option (`{value, label}`).
    pub fn creatable<T, Fut>(
        self,
        fields: impl IntoIterator<Item = impl Into<FieldBuilder>>,
        handler: impl Fn(T) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        T: CallbackData,
        Fut: Future<Output = Result<Value, AdminError>> + Send + 'static,
    {
        self.creatable_with_deps(fields, move |data: T, _deps| handler(data))
    }

    /// [`creatable`](Self::creatable) whose handler also gets the field's `depends_on()`
    /// values (client input: resolve a parent through its own query, as PHP's
    /// `creatable(fields, fn (array $validated, array $deps) => ...)`).
    pub fn creatable_with_deps<T, Fut>(
        self,
        fields: impl IntoIterator<Item = impl Into<FieldBuilder>>,
        handler: impl Fn(T, Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        T: CallbackData,
        Fut: Future<Output = Result<Value, AdminError>> + Send + 'static,
    {
        let handler: CreatableFn = decoding(
            |(data, deps)| Ok((decode_fields::<T>(data)?, deps)),
            move |(data, deps)| handler(data, deps),
        );
        self.creatable_with(fields, handler)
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

length_rules!(Text, Textarea, Password, Slug);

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

    /// The rule set for one content locale, replacing (not adding to) what applies there:
    /// the field's own rules on the default locale, `nullable` on the others. Server-only.
    pub fn rules_for_locale(mut self, locale: impl Into<String>, rules: impl IntoRules) -> Self {
        let locale = locale.into();
        let parsed = rules.into_rules(&self.name);
        self.locale_rules.retain(|(l, _)| *l != locale);
        self.locale_rules.push((locale, parsed));
        self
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
    /// Maximum number of files.
    pub fn max_files(self, count: u64) -> Self {
        self.put("maxFiles", count)
    }
}
