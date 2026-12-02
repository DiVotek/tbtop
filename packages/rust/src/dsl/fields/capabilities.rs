//! Methods shared by the kinds of one capability (`impl<K: HasOptions> ...`).

use std::future::Future;

use serde_json::{Map, Value};

use crate::error::AdminError;

use crate::dsl::callback::{from_async, from_sync};
use crate::dsl::enums::InputMode;
use crate::dsl::node::serialize_detached;
use crate::dsl::rules::Rule;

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
    /// Kinds holding files (`accept`, `max_files`).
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
