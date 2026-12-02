//! The open wire envelope (`Node`) and the conversions every builder shares.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::walk::Interactive;

/// The wire node described by `packages/contracts/structure.schema.json`
/// and interpreted by `@tbtop/inertia-admin`.
///
/// `kind`/`options`/`meta`/`name` are the wire envelope. A node also keeps the
/// server half of the builder it came from (closures) and the nodes embedded in
/// its options, so [`crate::dsl::PageRegistry::collect`] can find every
/// interactive builder with one walk. None of that is serialized.
#[must_use]
#[derive(Clone, Serialize, Deserialize)]
pub struct Node {
    /// Wire kind (`stack`, `form`, `text`, a custom block kind, ...).
    pub kind: String,
    /// Kind-specific options.
    pub options: Map<String, Value>,
    /// Client-evaluated meta (`hiddenIf`, `disabledIf`, `requiredIf`, `colSpan`).
    pub meta: Map<String, Value>,
    /// Optional node name (fields, forms, tables, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip, default = "included_by_default")]
    included: bool,
    /// Excluded from the wire by an `authorize()` gate, but still resolvable so the
    /// endpoint can answer 403 rather than 404.
    #[serde(skip)]
    pub(crate) denied: bool,
    /// The server half of the builder this node was made from.
    #[serde(skip)]
    pub(crate) interactive: Option<Interactive>,
    /// Skeletons (no options/meta) of the nodes embedded in `options`, for walks.
    #[serde(skip)]
    pub(crate) children: Vec<Node>,
}

const fn included_by_default() -> bool {
    true
}

impl std::fmt::Debug for Node {
    // Closures in `interactive` are not `Debug`; show the wire envelope only.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Node")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("options", &self.options)
            .field("meta", &self.meta)
            .field("included", &self.included)
            .finish_non_exhaustive()
    }
}

/// Equality of the wire envelope and inclusion; the server halves hold closures,
/// which have no meaningful equality.
impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.options == other.options
            && self.meta == other.meta
            && self.name == other.name
            && self.included == other.included
    }
}

impl Node {
    /// Creates a new wire node with empty options and meta.
    pub fn new(kind: impl Into<String>) -> Self {
        Self::with_parts(kind, Map::new(), None, Map::new())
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
            denied: false,
            interactive: None,
            children: Vec::new(),
        }
    }

    pub(crate) fn with_interactive(mut self, interactive: Interactive) -> Self {
        self.interactive = Some(interactive);
        self
    }

    pub(crate) fn with_embedded(mut self, embedded: Embedded) -> Self {
        self.children.extend(embedded.0);
        self
    }

    pub(crate) fn denied(mut self) -> Self {
        self.included = false;
        self.denied = true;
        self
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
    #[must_use]
    pub fn is_included(&self) -> bool {
        self.included
    }

    /// Sets an option key on this node.
    pub fn opt(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.options.insert(key.into(), value.into());
        self
    }

    /// Sets an option key to a list of child nodes (for custom container blocks),
    /// keeping their server halves reachable by the page walk.
    pub fn child_list(mut self, key: impl Into<String>, children: impl IntoNodes) -> Self {
        let mut embedded = Embedded::default();
        let list = embedded.list(children);
        self.options.insert(key.into(), list);
        self.with_embedded(embedded)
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
    #[must_use]
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("Node serialization is infallible")
    }

    /// The node without its wire options (what a parent keeps for walks).
    fn into_skeleton(self) -> Self {
        Self {
            options: Map::new(),
            meta: Map::new(),
            ..self
        }
    }
}

/// Accumulates nodes embedded in a parent's options: serializes each child for the
/// wire and keeps its skeleton so the page walk reaches nested builders.
#[derive(Default)]
pub(crate) struct Embedded(Vec<Node>);

impl Embedded {
    /// Serializes one child; `None` when it is excluded from the wire.
    pub(crate) fn one(&mut self, node: Node) -> Option<Value> {
        if node.is_included() {
            let value = node.to_value();
            self.0.push(node.into_skeleton());
            return Some(value);
        }
        if node.denied {
            self.0.push(node.into_skeleton());
        }
        None
    }

    /// Serializes a child list into a JSON array, dropping excluded children.
    pub(crate) fn list(&mut self, children: impl IntoNodes) -> Value {
        Value::Array(self.values(children))
    }

    /// Serializes a child list, dropping excluded children.
    pub(crate) fn values(&mut self, children: impl IntoNodes) -> Vec<Value> {
        children
            .into_nodes()
            .into_iter()
            .filter_map(|n| self.one(n))
            .collect()
    }
}

/// Trait implemented by every DSL builder that can produce a wire [`Node`].
pub trait IntoNode {
    /// Finalizes the builder into its wire node.
    fn into_node(self) -> Node;
}

impl IntoNode for Node {
    fn into_node(self) -> Node {
        self
    }
}

/// Converts a single builder, array, `Vec`, or heterogeneous tuple of [`IntoNode`] builders into `Vec<Node>`.
///
/// This lets container calls like `s.stack((heading, grid, section))` or `s.section().schema(table)`
/// omit `.into_node()` boilerplate completely.
pub trait IntoNodes {
    /// Finalizes every builder into its wire node.
    fn into_nodes(self) -> Vec<Node>;
}

impl IntoNodes for () {
    fn into_nodes(self) -> Vec<Node> {
        Vec::new()
    }
}

impl<T: IntoNode> IntoNodes for T {
    fn into_nodes(self) -> Vec<Node> {
        vec![self.into_node()]
    }
}

impl<T: IntoNode> IntoNodes for Vec<T> {
    fn into_nodes(self) -> Vec<Node> {
        self.into_iter().map(IntoNode::into_node).collect()
    }
}

impl<T: IntoNode, const N: usize> IntoNodes for [T; N] {
    fn into_nodes(self) -> Vec<Node> {
        self.into_iter().map(IntoNode::into_node).collect()
    }
}

macro_rules! impl_into_nodes_tuples {
    ($($name:ident : $idx:tt),+) => {
        impl<$($name: IntoNode),+> IntoNodes for ($($name,)+) {
            fn into_nodes(self) -> Vec<Node> {
                vec![$(self.$idx.into_node()),+]
            }
        }
    };
}

impl_into_nodes_tuples!(T0: 0);
impl_into_nodes_tuples!(T0: 0, T1: 1);
impl_into_nodes_tuples!(T0: 0, T1: 1, T2: 2);
impl_into_nodes_tuples!(T0: 0, T1: 1, T2: 2, T3: 3);
impl_into_nodes_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4);
impl_into_nodes_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5);
impl_into_nodes_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6);
impl_into_nodes_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7);
impl_into_nodes_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8);
impl_into_nodes_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8, T9: 9);
impl_into_nodes_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8, T9: 9, T10: 10);
impl_into_nodes_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8, T9: 9, T10: 10, T11: 11);
impl_into_nodes_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8, T9: 9, T10: 10, T11: 11, T12: 12);
impl_into_nodes_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8, T9: 9, T10: 10, T11: 11, T12: 12, T13: 13);
impl_into_nodes_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8, T9: 9, T10: 10, T11: 11, T12: 12, T13: 13, T14: 14);
impl_into_nodes_tuples!(T0: 0, T1: 1, T2: 2, T3: 3, T4: 4, T5: 5, T6: 6, T7: 7, T8: 8, T9: 9, T10: 10, T11: 11, T12: 12, T13: 13, T14: 14, T15: 15);

/// Serializes a child list without keeping skeletons (content that must stay out of
/// the page walk, e.g. a creatable mini-form or filter fields resolved through their table).
pub(crate) fn serialize_detached(children: impl IntoNodes) -> Vec<Value> {
    children
        .into_nodes()
        .into_iter()
        .filter(Node::is_included)
        .map(|n| n.to_value())
        .collect()
}

/// Icon placement relative to a label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconPosition {
    /// Before the label (default).
    #[default]
    Left,
    /// After the label.
    Right,
}

/// Icon wire object `{ name, position }`.
#[must_use]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Icon {
    /// Icon name from the client icon registry.
    pub name: String,
    /// Placement relative to the label.
    pub position: IconPosition,
}

impl Icon {
    /// An icon at the given position.
    pub fn new(name: impl Into<String>, position: IconPosition) -> Self {
        Self {
            name: name.into(),
            position,
        }
    }

    /// Serializes the icon into its wire object.
    #[must_use]
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("Icon serialization is infallible")
    }
}

/// Grid column count or responsive spec (`1..=8` or `{ sm, md, lg, xl }`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ColumnsSpec {
    /// One count at every breakpoint.
    Fixed(u8),
    /// Per-breakpoint counts.
    Responsive(Breakpoints),
}

/// Smallest column count the schema allows.
pub const MIN_COLUMNS: u8 = 1;
/// Largest column count the schema allows.
pub const MAX_COLUMNS: u8 = 8;

fn checked_columns(n: u8) -> u8 {
    assert!(
        (MIN_COLUMNS..=MAX_COLUMNS).contains(&n),
        "column count must be within {MIN_COLUMNS}..={MAX_COLUMNS}, got {n}"
    );
    n
}

impl ColumnsSpec {
    /// Serializes the spec into its wire value.
    #[must_use]
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("ColumnsSpec serialization is infallible")
    }
}

/// Panics when `n` is outside `1..=8` (an authoring error, like an invalid literal).
impl From<u8> for ColumnsSpec {
    fn from(n: u8) -> Self {
        Self::Fixed(checked_columns(n))
    }
}

impl From<Breakpoints> for ColumnsSpec {
    fn from(b: Breakpoints) -> Self {
        Self::Responsive(b)
    }
}

/// Responsive breakpoint map (`sm`, `md`, `lg`, `xl`), each `1..=8`.
#[must_use]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Breakpoints {
    #[serde(skip_serializing_if = "Option::is_none")]
    sm: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    md: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lg: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    xl: Option<u8>,
}

impl Breakpoints {
    /// An empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// Columns from the `sm` breakpoint.
    pub fn sm(mut self, n: u8) -> Self {
        self.sm = Some(checked_columns(n));
        self
    }

    /// Columns from the `md` breakpoint.
    pub fn md(mut self, n: u8) -> Self {
        self.md = Some(checked_columns(n));
        self
    }

    /// Columns from the `lg` breakpoint.
    pub fn lg(mut self, n: u8) -> Self {
        self.lg = Some(checked_columns(n));
        self
    }

    /// Columns from the `xl` breakpoint.
    pub fn xl(mut self, n: u8) -> Self {
        self.xl = Some(checked_columns(n));
        self
    }
}
