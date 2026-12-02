//! The type model the generator builds from the schema, independent of printing.

pub type Result<T> = std::result::Result<T, String>;

/// A Rust type expression.
#[derive(Clone, Debug)]
pub enum Ty {
    Str,
    Int,
    Num,
    Bool,
    /// Any JSON value (a schema with no type).
    Any,
    /// `{"type": "object"}` with nothing else: an open JSON object.
    Object,
    /// An object whose values all follow one schema.
    Map(Box<Ty>),
    Vec(Box<Ty>),
    Named(String),
    Boxed(Box<Ty>),
    /// The value may be JSON `null`.
    Nullable(Box<Ty>),
    /// The `O` parameter of the generic node envelope.
    Param,
}

#[derive(Debug)]
pub struct Field {
    pub json: String,
    pub ty: Ty,
    pub required: bool,
}

#[derive(Debug)]
pub struct Variant {
    pub name: String,
    /// The tag value of an internally tagged variant.
    pub rename: Option<String>,
    pub ty: Ty,
}

#[derive(Debug)]
pub enum Matcher {
    Exact(String),
    Prefix(String),
}

#[derive(Debug)]
pub struct Arm {
    pub variant: String,
    pub options: String,
    pub matcher: Matcher,
}

#[derive(Debug)]
pub enum Def {
    Struct {
        name: String,
        doc: String,
        fields: Vec<Field>,
        /// `additionalProperties: false`.
        closed: bool,
        /// Open per-kind options flatten the shared container options in.
        base: Option<String>,
        generic: bool,
    },
    Enum {
        name: String,
        doc: String,
        values: Vec<String>,
    },
    Tagged {
        name: String,
        doc: String,
        tag: String,
        variants: Vec<Variant>,
    },
    Untagged {
        name: String,
        doc: String,
        variants: Vec<Variant>,
    },
    Alias {
        name: String,
        doc: String,
        ty: Ty,
    },
    NodeEnum {
        envelope: String,
        envelope_fields: Vec<String>,
        arms: Vec<Arm>,
        fallback: String,
    },
}

impl Def {
    pub fn name(&self) -> &str {
        match self {
            Self::Struct { name, .. }
            | Self::Enum { name, .. }
            | Self::Tagged { name, .. }
            | Self::Untagged { name, .. }
            | Self::Alias { name, .. } => name,
            Self::NodeEnum { .. } => NODE,
        }
    }
}

/// The generated typed node enum.
pub const NODE: &str = "Node";
