//! Typed enums for the closed wire vocabularies of `structure.schema.json`.

use serde::{Deserialize, Serialize};

/// Declares a closed wire vocabulary: serde names, `as_str`, `Display`, and `Into<String>`.
macro_rules! wire_enum {
    (
        $(#[$meta:meta])*
        $name:ident {
            $( $(#[$vmeta:meta])* $variant:ident => $wire:literal ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $name {
            $( $(#[$vmeta])* #[serde(rename = $wire)] $variant ),+
        }

        impl $name {
            /// The wire spelling.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $( Self::$variant => $wire ),+
                }
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl From<$name> for String {
            fn from(v: $name) -> Self {
                v.as_str().into()
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                self.as_str()
            }
        }
    };
}

wire_enum! {
    /// Semantic color token used by actions, badges, alerts, environment indicators, etc.
    ///
    /// Color options on the wire are open strings; this enum names the theme tokens.
    Color {
        /// `primary`
        Primary => "primary",
        /// `secondary`
        Secondary => "secondary",
        /// `success`
        Success => "success",
        /// `warning`
        Warning => "warning",
        /// `danger`
        Danger => "danger",
        /// `info`
        Info => "info",
        /// `neutral`
        Neutral => "neutral",
        /// `gray`
        Gray => "gray",
    }
}

wire_enum! {
    /// Visual style preset applied to the panel (`style-preset-<name>` on `<html>`).
    StylePreset {
        /// `vega`
        Vega => "vega",
        /// `nova`
        Nova => "nova",
        /// `maia`
        Maia => "maia",
        /// `lyra`
        Lyra => "lyra",
        /// `mira`
        Mira => "mira",
        /// `luma`
        Luma => "luma",
        /// `sera`
        Sera => "sera",
        /// `rhea`
        Rhea => "rhea",
    }
}

wire_enum! {
    /// Maximum page content width preset.
    MaxWidth {
        /// `sm`
        Sm => "sm",
        /// `md`
        Md => "md",
        /// `lg`
        Lg => "lg",
        /// `xl`
        Xl => "xl",
        /// `2xl`
        Xl2 => "2xl",
        /// `3xl`
        Xl3 => "3xl",
        /// `4xl`
        Xl4 => "4xl",
        /// `5xl`
        Xl5 => "5xl",
        /// `6xl`
        Xl6 => "6xl",
        /// `7xl`
        Xl7 => "7xl",
        /// `full`
        Full => "full",
        /// `prose`
        Prose => "prose",
    }
}

wire_enum! {
    /// UI density preset.
    Density {
        /// `default`
        Default => "default",
        /// `compact`
        Compact => "compact",
    }
}

wire_enum! {
    /// Default theme mode.
    ThemeMode {
        /// `light`
        Light => "light",
        /// `dark`
        Dark => "dark",
        /// `system`
        System => "system",
    }
}

wire_enum! {
    /// Modal width preset (`actionSpec` `size`).
    ModalSize {
        /// `sm`
        Sm => "sm",
        /// `md`
        Md => "md",
        /// `lg`
        Lg => "lg",
        /// `xl`
        Xl => "xl",
        /// `2xl`
        Xl2 => "2xl",
        /// `3xl`
        Xl3 => "3xl",
        /// `4xl`
        Xl4 => "4xl",
        /// `5xl`
        Xl5 => "5xl",
        /// `6xl`
        Xl6 => "6xl",
        /// `7xl`
        Xl7 => "7xl",
        /// `full`
        Full => "full",
    }
}

wire_enum! {
    /// Action button size.
    ButtonSize {
        /// `sm`
        Sm => "sm",
        /// `md`
        Md => "md",
        /// `lg`
        Lg => "lg",
    }
}

wire_enum! {
    /// Table sort direction.
    SortDir {
        /// `asc`
        Asc => "asc",
        /// `desc`
        Desc => "desc",
    }
}

wire_enum! {
    /// Stat card delta trend direction.
    DeltaDirection {
        /// `up`
        Up => "up",
        /// `down`
        Down => "down",
        /// `flat`
        Flat => "flat",
    }
}

wire_enum! {
    /// Typography variant for `displayText`.
    TextVariant {
        /// `body`
        Body => "body",
        /// `heading`
        Heading => "heading",
        /// `subheading`
        Subheading => "subheading",
        /// `muted`
        Muted => "muted",
        /// `caption`
        Caption => "caption",
    }
}

wire_enum! {
    /// Client context a server action needs (`row`, `selection`, `form`).
    Need {
        /// The clicked table row.
        Row => "row",
        /// The selected table rows.
        Selection => "selection",
        /// The surrounding form's values.
        Form => "form",
    }
}

wire_enum! {
    /// Mobile virtual keyboard hint for text and number fields.
    InputMode {
        /// `none`
        None => "none",
        /// `text`
        Text => "text",
        /// `decimal`
        Decimal => "decimal",
        /// `numeric`
        Numeric => "numeric",
        /// `tel`
        Tel => "tel",
        /// `search`
        Search => "search",
        /// `email`
        Email => "email",
        /// `url`
        Url => "url",
    }
}

wire_enum! {
    /// Stored file visibility for `upload`.
    Visibility {
        /// `public`
        Public => "public",
        /// `private`
        Private => "private",
    }
}

wire_enum! {
    /// What a dependent options field does while a `depends_on()` parent is empty.
    WhenParentEmpty {
        /// `disabled`: the field is disabled and fires no request (the client default).
        Disabled => "disabled",
        /// `empty`: the field stays enabled and lists nothing.
        Empty => "empty",
    }
}

wire_enum! {
    /// Image conversion target for `upload`.
    ImageFormat {
        /// `webp`
        Webp => "webp",
        /// `jpeg`
        Jpeg => "jpeg",
        /// `png`
        Png => "png",
    }
}

wire_enum! {
    /// Chart type (`chart:<type>` node kind).
    ChartType {
        /// `line`
        Line => "line",
        /// `bar`
        Bar => "bar",
        /// `area`
        Area => "area",
        /// `pie`
        Pie => "pie",
        /// `donut`
        Donut => "donut",
    }
}

wire_enum! {
    /// Accent color of a `list` item.
    ListItemColor {
        /// `success`
        Success => "success",
        /// `warning`
        Warning => "warning",
        /// `danger`
        Danger => "danger",
        /// `muted`
        Muted => "muted",
    }
}

wire_enum! {
    /// Main axis of a `flex` container.
    FlexDirection {
        /// `row`
        Row => "row",
        /// `col`
        Col => "col",
    }
}

wire_enum! {
    /// Main-axis distribution of a `flex` container.
    Justify {
        /// `start`
        Start => "start",
        /// `center`
        Center => "center",
        /// `end`
        End => "end",
        /// `between`
        Between => "between",
        /// `around`
        Around => "around",
        /// `evenly`
        Evenly => "evenly",
    }
}

wire_enum! {
    /// Cross-axis alignment of a `flex` container.
    Align {
        /// `start`
        Start => "start",
        /// `center`
        Center => "center",
        /// `end`
        End => "end",
        /// `stretch`
        Stretch => "stretch",
        /// `baseline`
        Baseline => "baseline",
    }
}

wire_enum! {
    /// Where a table shows its filters.
    FiltersLayout {
        /// In a modal.
        Modal => "modal",
        /// Above the table.
        Inline => "inline",
        /// In a side panel.
        Aside => "aside",
    }
}

wire_enum! {
    /// Width of the table filters modal.
    FiltersFormWidth {
        /// `sm`
        Sm => "sm",
        /// `md`
        Md => "md",
        /// `lg`
        Lg => "lg",
        /// `full`
        Full => "full",
    }
}

wire_enum! {
    /// How an `actionGroup` or locale switcher renders its entries.
    MenuStyle {
        /// Side-by-side buttons.
        Buttons => "buttons",
        /// A dropdown menu.
        Dropdown => "dropdown",
    }
}

wire_enum! {
    /// Horizontal alignment of a table column.
    ColumnAlign {
        /// `left`
        Left => "left",
        /// `center`
        Center => "center",
        /// `right`
        Right => "right",
    }
}

wire_enum! {
    /// Table width from which a column shows by default
    /// ([`Column::visible_from`](crate::dsl::Column::visible_from)): Tailwind container sizes.
    Breakpoint {
        /// `sm`, 24rem
        Sm => "sm",
        /// `md`, 28rem
        Md => "md",
        /// `lg`, 32rem
        Lg => "lg",
        /// `xl`, 36rem
        Xl => "xl",
    }
}

wire_enum! {
    /// Surface style of a `section`.
    SectionVariant {
        /// `card`
        Card => "card",
        /// `plain`
        Plain => "plain",
    }
}
