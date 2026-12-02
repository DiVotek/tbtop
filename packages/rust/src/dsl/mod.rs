pub mod action;
pub mod blocks;
pub mod cond;
pub mod context;
pub mod effects;
pub mod enums;
pub mod fields;
pub mod form;
pub mod layout;
pub mod node;
pub mod rules;
pub mod s;
pub mod table;
pub mod typed_fields;
pub mod widgets;

pub use action::{ActionBuilder, ActionCtx, ExportAction};
pub use blocks::{
    AlertBlock, BadgeSpec, DisplayImageBlock, DisplayKeyValueBlock, DisplayRichtextBlock,
    DisplayValueBlock, HtmlBlock, IconMapSpec, MarkdownBlock, TextBlock, format_decimal,
    format_php_date,
};
pub use cond::Cond;
pub use context::{AuthUser, RenderContext};
pub use effects::{Effect, Effects};
pub use enums::{
    ButtonSize, Color, DeltaDirection, Density, InputMode, MaxWidth, ModalSize, Need, SortDir,
    StylePreset, TextVariant, ThemeMode,
};
pub use fields::{DisabledRange, Embed, FIELD_KINDS, FieldBuilder, FieldOption};
pub use form::{FormBuilder, FormChild, FormSubmitCtx, IntoFormChildren};
pub use layout::{FlexOpts, LayoutOpts, SectionOpts, TabSpec};
pub use node::{Breakpoints, ColumnsSpec, IntoNode, IntoNodes, Node};
pub use rules::{
    IntoRuleStrings, IntoRules, Pattern, PatternError, Rule, RuleError, cond_to_required_rule,
    to_constraints,
};
pub use s::{Registry, S};
pub use table::{Column, Summary, Tab, TableBuilder};
pub use typed_fields::{
    Field, HasAsyncOptions, HasMultiple, HasNumericBounds, HasOptions, HasTranslatable,
    kind as field_kind,
};
pub use widgets::{ChartBuilder, ListBuilder, ListItem, LiveRegion, Stat};

macro_rules! impl_single_into_nodes {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl IntoNodes for $ty {
                fn into_nodes(self) -> Vec<Node> {
                    vec![self.into_node()]
                }
            }
        )+
    };
}

impl_single_into_nodes!(
    TextBlock,
    HtmlBlock,
    MarkdownBlock,
    AlertBlock,
    DisplayValueBlock,
    DisplayImageBlock,
    DisplayRichtextBlock,
    DisplayKeyValueBlock,
    FieldBuilder,
    ActionBuilder,
    FormBuilder,
    TableBuilder,
    Stat,
    ChartBuilder,
    ListBuilder,
    LiveRegion,
);

/// Builds a `Vec<Node>` from any mix of [`IntoNode`] builders without `.into_node()` calls.
#[macro_export]
macro_rules! nodes {
    () => {
        ::std::vec::Vec::<$crate::dsl::Node>::new()
    };
    ($($item:expr),+ $(,)?) => {
        ::std::vec![$($crate::dsl::IntoNode::into_node($item)),+]
    };
}

/// Builds a `Vec<FormChild>` from any mix of `impl Into<FormChild>` items without `FormChild::*` wrappers.
#[macro_export]
macro_rules! form_children {
    () => {
        ::std::vec::Vec::<$crate::dsl::FormChild>::new()
    };
    ($($item:expr),+ $(,)?) => {
        ::std::vec![$($crate::dsl::FormChild::from($item)),+]
    };
}

/// Builds a `Vec<FieldBuilder>` from any mix of typed [`Field<K>`] or [`FieldBuilder`] items.
#[macro_export]
macro_rules! fields {
    () => {
        ::std::vec::Vec::<$crate::dsl::FieldBuilder>::new()
    };
    ($($item:expr),+ $(,)?) => {
        ::std::vec![$($crate::dsl::FieldBuilder::from($item)),+]
    };
}
