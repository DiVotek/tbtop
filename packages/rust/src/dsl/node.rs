use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The wire node described by `packages/contracts/structure.schema.json`
/// and interpreted by `@tbtop/inertia-admin`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub kind: String,
    pub options: Map<String, Value>,
    pub meta: Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip)]
    included: bool,
}

impl Node {
    /// Creates a new wire node with empty options and meta.
    pub fn new(kind: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            options: Map::new(),
            meta: Map::new(),
            name: None,
            included: true,
        }
    }

    /// Creates a node with options, optional name, and meta.
    pub fn with_parts(
        kind: impl Into<String>,
        options: Map<String, Value>,
        name: Option<String>,
        meta: Map<String, Value>,
    ) -> Self {
        Self {
            kind: kind.into(),
            options,
            meta,
            name,
            included: true,
        }
    }

    /// Conditional existence: when `false`, the parent drops this node.
    pub fn when(mut self, condition: bool) -> Self {
        self.included = condition;
        self
    }

    /// Conditional existence evaluated lazily.
    pub fn when_fn(mut self, f: impl FnOnce() -> bool) -> Self {
        self.included = f();
        self
    }

    /// Whether this node should be included in its parent's child list.
    pub fn is_included(&self) -> bool {
        self.included
    }

    /// Sets an option key on this node.
    pub fn opt(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.options.insert(key.into(), value.into());
        self
    }

    /// Sets a meta key on this node.
    pub fn meta_entry(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.meta.insert(key.into(), value.into());
        self
    }

    /// Sets the node's optional `name`.
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Replaces the options map while preserving kind, name, meta, and inclusion.
    pub fn with_options(mut self, options: Map<String, Value>) -> Self {
        self.options = options;
        self
    }

    /// Converts this node into a `serde_json::Value`.
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("Node serialization is infallible")
    }
}

/// Trait implemented by every DSL builder that can produce a wire [`Node`].
pub trait IntoNode {
    fn into_node(self) -> Node;
}

impl IntoNode for Node {
    fn into_node(self) -> Node {
        self
    }
}

/// Collects a list of child nodes, dropping any excluded by `.when(false)` or `.authorize(...)`.
pub fn collect_children<I, T>(children: I) -> Vec<Value>
where
    I: IntoIterator<Item = T>,
    T: IntoNode,
{
    children
        .into_iter()
        .map(IntoNode::into_node)
        .filter(Node::is_included)
        .map(|n| n.to_value())
        .collect()
}

/// Helper to create an icon wire object `{ name, position }`.
pub fn icon_value(name: impl Into<String>, position: &str) -> Value {
    let mut map = Map::new();
    map.insert("name".into(), Value::String(name.into()));
    map.insert("position".into(), Value::String(position.into()));
    Value::Object(map)
}

/// Responsive columns or single integer spec (`1..=8` or `{ sm, md, lg, xl }`).
#[derive(Debug, Clone, PartialEq)]
pub enum ColumnsSpec {
    Fixed(u8),
    Responsive(Map<String, Value>),
}

impl ColumnsSpec {
    pub fn to_value(&self) -> Value {
        match self {
            Self::Fixed(n) => Value::Number((*n).into()),
            Self::Responsive(m) => Value::Object(m.clone()),
        }
    }
}

impl From<u8> for ColumnsSpec {
    fn from(n: u8) -> Self {
        Self::Fixed(n)
    }
}

impl From<usize> for ColumnsSpec {
    fn from(n: usize) -> Self {
        Self::Fixed(n as u8)
    }
}

impl From<i32> for ColumnsSpec {
    fn from(n: i32) -> Self {
        Self::Fixed(n as u8)
    }
}

impl From<u32> for ColumnsSpec {
    fn from(n: u32) -> Self {
        Self::Fixed(n as u8)
    }
}

/// Helper to build a responsive breakpoint map (`sm`, `md`, `lg`, `xl`).
#[derive(Debug, Clone, Default)]
pub struct Breakpoints(Map<String, Value>);

impl Breakpoints {
    pub fn new() -> Self {
        Self(Map::new())
    }

    pub fn sm(mut self, n: u8) -> Self {
        self.0.insert("sm".into(), Value::Number(n.into()));
        self
    }

    pub fn md(mut self, n: u8) -> Self {
        self.0.insert("md".into(), Value::Number(n.into()));
        self
    }

    pub fn lg(mut self, n: u8) -> Self {
        self.0.insert("lg".into(), Value::Number(n.into()));
        self
    }

    pub fn xl(mut self, n: u8) -> Self {
        self.0.insert("xl".into(), Value::Number(n.into()));
        self
    }
}

impl From<Breakpoints> for ColumnsSpec {
    fn from(b: Breakpoints) -> Self {
        Self::Responsive(b.0)
    }
}
