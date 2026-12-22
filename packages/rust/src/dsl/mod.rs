//! The structure DSL: builders that serialize to the wire grammar of
//! `packages/contracts/structure.schema.json`.

pub mod action;
pub mod blocks;
pub mod callback;
pub mod cond;
pub mod context;
pub mod effects;
pub mod enums;
pub mod fields;
pub mod form;
pub mod format;
pub mod layout;
pub mod node;
pub mod rule_walker;
pub mod rules;
pub mod s;
pub mod table;
pub mod walk;
pub mod widgets;

pub use action::{ActionBuilder, ActionCtx, RowCtx, SelectionCtx, export_action};
pub use blocks::{
    AlertBlock, BadgeSpec, DisplayImageBlock, DisplayKeyValueBlock, DisplayRichtextBlock,
    DisplayValueBlock, HtmlBlock, IconMapSpec, MarkdownBlock, TextBlock,
};
pub use callback::{Callback, CallbackData};
pub use cond::{CmpOp, Cond, UnknownCmpOp};
pub use context::{AuthUser, RenderContext};
pub use effects::{Effect, Effects, NotifyLevel};
pub use enums::{
    Align, Breakpoint, ButtonSize, ChartType, Color, ColumnAlign, DeltaDirection, Density,
    FiltersFormWidth, FiltersLayout, FlexDirection, ImageFormat, InputMode, Justify, ListItemColor,
    MaxWidth, MenuStyle, ModalSize, Need, SectionVariant, SortDir, StylePreset, TextVariant,
    ThemeMode, Visibility, WhenParentEmpty,
};
pub use fields::{
    DisabledRange, Dynamic, Embed, FIELD_KINDS, FieldBuilder, FieldOption, HasAsyncOptions,
    HasFiles, HasInputMode, HasMask, HasMultiple, HasNumericBounds, HasOptions, HasTranslatable,
    OptionDisplay, kind as field_kind,
};
pub use form::{FormBuilder, FormChild, FormSubmitCtx, IntoFormChildren};
pub use format::{format_php_date, kind_format, number_format};
pub use layout::{
    CollapsibleBuilder, FlexBuilder, GridBuilder, RowBuilder, SectionBuilder, StackBuilder,
    TabPanel, TabsBuilder,
};
pub use node::{Breakpoints, ColumnsSpec, Icon, IconPosition, IntoNode, IntoNodes, Node};
pub use rule_walker::{ContentLocales, attribute_entries_of, rule_entries_of};
pub use rules::{
    IntoRuleStrings, IntoRules, Pattern, PatternError, Rule, RuleError, cond_to_required_rule,
    to_constraints,
};
pub use s::S;
pub use table::{BooleanDisplay, Column, InlineSaveCtx, Summary, SummaryKind, Tab, TableBuilder};
pub use walk::PageRegistry;
pub use widgets::{ChartBuilder, ListBuilder, ListItem, LiveRegion, Stat};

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

/// Builds a `Vec<FieldBuilder>` from any mix of typed and untyped field builders.
#[macro_export]
macro_rules! fields {
    () => {
        ::std::vec::Vec::<$crate::dsl::FieldBuilder>::new()
    };
    ($($item:expr),+ $(,)?) => {
        ::std::vec![$(<$crate::dsl::FieldBuilder>::from($item)),+]
    };
}
