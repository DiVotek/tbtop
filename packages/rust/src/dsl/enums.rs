//! Typed enums for Tabletop closed wire vocabularies (no runtime panics on typos).

use serde::{Deserialize, Serialize};

/// Semantic color token used by actions, badges, alerts, environment indicators, etc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    Primary,
    Secondary,
    Success,
    Warning,
    Danger,
    Info,
    Neutral,
    Gray,
}

impl Color {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Secondary => "secondary",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Danger => "danger",
            Self::Info => "info",
            Self::Neutral => "neutral",
            Self::Gray => "gray",
        }
    }
}

impl From<Color> for String {
    fn from(c: Color) -> Self {
        c.as_str().into()
    }
}

impl AsRef<str> for Color {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// Visual style preset applied to the panel (`style-preset-<name>` on `<html>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StylePreset {
    Vega,
    Nova,
    Maia,
    Lyra,
    Mira,
    Luma,
    Sera,
    Rhea,
}

impl StylePreset {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vega => "vega",
            Self::Nova => "nova",
            Self::Maia => "maia",
            Self::Lyra => "lyra",
            Self::Mira => "mira",
            Self::Luma => "luma",
            Self::Sera => "sera",
            Self::Rhea => "rhea",
        }
    }
}

impl From<StylePreset> for String {
    fn from(p: StylePreset) -> Self {
        p.as_str().into()
    }
}

/// Maximum page content width preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MaxWidth {
    Sm,
    Md,
    Lg,
    Xl,
    Xl2,
    Xl3,
    Xl4,
    Xl5,
    Xl6,
    Xl7,
    Full,
    Prose,
}

impl MaxWidth {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
            Self::Xl => "xl",
            Self::Xl2 => "2xl",
            Self::Xl3 => "3xl",
            Self::Xl4 => "4xl",
            Self::Xl5 => "5xl",
            Self::Xl6 => "6xl",
            Self::Xl7 => "7xl",
            Self::Full => "full",
            Self::Prose => "prose",
        }
    }
}

impl From<MaxWidth> for String {
    fn from(w: MaxWidth) -> Self {
        w.as_str().into()
    }
}

/// UI density preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    Default,
    Compact,
}

impl Density {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Compact => "compact",
        }
    }
}

impl From<Density> for String {
    fn from(d: Density) -> Self {
        d.as_str().into()
    }
}

/// Default theme mode (`light`, `dark`, `system`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Light,
    Dark,
    System,
}

impl ThemeMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }
}

impl From<ThemeMode> for String {
    fn from(m: ThemeMode) -> Self {
        m.as_str().into()
    }
}

/// Modal width preset (`sm`, `md`, `lg`, `xl`, `2xl`, `full`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ModalSize {
    Sm,
    Md,
    Lg,
    Xl,
    Xl2,
    Full,
}

impl ModalSize {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
            Self::Xl => "xl",
            Self::Xl2 => "2xl",
            Self::Full => "full",
        }
    }
}

impl From<ModalSize> for String {
    fn from(s: ModalSize) -> Self {
        s.as_str().into()
    }
}

/// Action button size (`sm`, `md`, `lg`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ButtonSize {
    Sm,
    Md,
    Lg,
}

impl ButtonSize {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
        }
    }
}

impl From<ButtonSize> for String {
    fn from(s: ButtonSize) -> Self {
        s.as_str().into()
    }
}

/// Table sort direction (`asc` / `desc`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortDir {
    Asc,
    Desc,
}

impl SortDir {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Asc => "asc",
            Self::Desc => "desc",
        }
    }
}

impl From<SortDir> for String {
    fn from(d: SortDir) -> Self {
        d.as_str().into()
    }
}

/// Stat card delta trend direction (`up` / `down` / `flat`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeltaDirection {
    Up,
    Down,
    Flat,
}

impl DeltaDirection {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::Flat => "flat",
        }
    }
}

impl From<DeltaDirection> for String {
    fn from(d: DeltaDirection) -> Self {
        d.as_str().into()
    }
}

/// Typography variant for `displayText`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextVariant {
    Body,
    Heading,
    Subheading,
    Muted,
    Caption,
}

impl TextVariant {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Body => "body",
            Self::Heading => "heading",
            Self::Subheading => "subheading",
            Self::Muted => "muted",
            Self::Caption => "caption",
        }
    }
}

impl From<TextVariant> for String {
    fn from(v: TextVariant) -> Self {
        v.as_str().into()
    }
}

/// Server-action context dependency (`row`, `selection`, `form`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Need {
    Row,
    Selection,
    Form,
}

impl Need {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Row => "row",
            Self::Selection => "selection",
            Self::Form => "form",
        }
    }
}

impl From<Need> for String {
    fn from(n: Need) -> Self {
        n.as_str().into()
    }
}

/// Mobile virtual keyboard hint for text fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputMode {
    Text,
    Decimal,
    Numeric,
    Tel,
    Search,
    Email,
    Url,
}

impl InputMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Decimal => "decimal",
            Self::Numeric => "numeric",
            Self::Tel => "tel",
            Self::Search => "search",
            Self::Email => "email",
            Self::Url => "url",
        }
    }
}

impl From<InputMode> for String {
    fn from(m: InputMode) -> Self {
        m.as_str().into()
    }
}
