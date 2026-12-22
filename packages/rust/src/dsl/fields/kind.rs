//! Kind markers for [`FieldBuilder<K>`](super::FieldBuilder), one per wire field kind.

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
