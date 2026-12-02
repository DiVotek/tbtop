//! Layout containers (`stack`, `row`, `flex`, `grid`, `section`, `tabs`, ...) and chrome nodes.

use serde_json::{Map, Value};

use super::enums::{Align, FlexDirection, Justify, MenuStyle, SectionVariant};
use super::node::{ColumnsSpec, Embedded, Icon, IconPosition, IntoNode, IntoNodes, Node};

/// `gap`, `class`, `colSpan` and `colStart`: the options every container shares.
#[derive(Debug, Clone, Default)]
struct LayoutParts {
    class: Option<String>,
    gap: Option<u8>,
    col_span: Option<ColumnsSpec>,
    col_start: Option<ColumnsSpec>,
}

impl LayoutParts {
    fn set_gap(&mut self, gap: u8) {
        assert!(gap <= 12, "gap must be between 0 and 12");
        self.gap = Some(gap);
    }

    /// Writes the options in wire order: `gap`, `class`, `colSpan`, `colStart`.
    fn apply(self, opts: &mut Map<String, Value>) {
        if let Some(gap) = self.gap {
            opts.insert("gap".into(), Value::Number(gap.into()));
        }
        self.apply_placement(opts);
    }

    /// Writes `class`, `colSpan` and `colStart` (no `gap`).
    fn apply_placement(self, opts: &mut Map<String, Value>) {
        if let Some(class) = self.class {
            opts.insert("class".into(), Value::String(class));
        }
        if let Some(span) = self.col_span {
            opts.insert("colSpan".into(), span.to_value());
        }
        if let Some(start) = self.col_start {
            opts.insert("colStart".into(), start.to_value());
        }
    }
}

/// `class`, `column_span`, `column_start` (and `gap` when the container has one) on a builder
/// with a `parts: LayoutParts` field, plus `schema` for its `children: Vec<Node>`.
macro_rules! layout_setters {
    ($ty:ty, gap) => {
        impl $ty {
            /// Gap between children, `0..=12`.
            ///
            /// # Panics
            ///
            /// Panics when `gap` is above 12.
            pub fn gap(mut self, gap: u8) -> Self {
                self.parts.set_gap(gap);
                self
            }
        }
        layout_setters!($ty);
    };
    ($ty:ty) => {
        impl $ty {
            /// Extra CSS classes.
            pub fn class(mut self, class: impl Into<String>) -> Self {
                self.parts.class = Some(class.into());
                self
            }

            /// Columns spanned inside a parent grid.
            pub fn column_span(mut self, span: impl Into<ColumnsSpec>) -> Self {
                self.parts.col_span = Some(span.into());
                self
            }

            /// Start column inside a parent grid.
            pub fn column_start(mut self, start: impl Into<ColumnsSpec>) -> Self {
                self.parts.col_start = Some(start.into());
                self
            }

            /// The container's children.
            pub fn schema(mut self, children: impl IntoNodes) -> Self {
                self.children = children.into_nodes();
                self
            }
        }
    };
}

/// Builders for the plain `stack` / `row` / `aside` containers.
macro_rules! plain_container {
    ($(#[$doc:meta])* $name:ident, $kind:literal) => {
        $(#[$doc])*
        #[must_use]
        #[derive(Debug, Clone, Default)]
        pub struct $name {
            parts: LayoutParts,
            children: Vec<Node>,
        }

        impl $name {
            /// An empty container; add children with `schema`.
            pub fn new() -> Self {
                Self::default()
            }
        }

        layout_setters!($name, gap);

        impl IntoNode for $name {
            fn into_node(self) -> Node {
                let mut opts = Map::new();
                self.parts.apply(&mut opts);
                container($kind, opts, self.children)
            }
        }
    };
}

plain_container!(
    /// Vertical stack (`s.stack_layout()`; `s.stack(children)` is the short form).
    StackBuilder,
    "stack"
);
plain_container!(
    /// Horizontal row (`s.row_layout()`; `s.row(children)` is the short form).
    RowBuilder,
    "row"
);

/// Grid container (`s.grid(cols)`).
#[must_use]
#[derive(Debug, Clone)]
pub struct GridBuilder {
    cols: ColumnsSpec,
    parts: LayoutParts,
    children: Vec<Node>,
}

impl GridBuilder {
    /// A grid with `cols` columns (a fixed count or per-breakpoint [`super::Breakpoints`]).
    pub fn new(cols: impl Into<ColumnsSpec>) -> Self {
        Self {
            cols: cols.into(),
            parts: LayoutParts::default(),
            children: Vec::new(),
        }
    }
}

layout_setters!(GridBuilder, gap);

impl IntoNode for GridBuilder {
    fn into_node(self) -> Node {
        let mut opts = Map::new();
        opts.insert("cols".into(), self.cols.to_value());
        self.parts.apply(&mut opts);
        container("grid", opts, self.children)
    }
}

/// Flexbox container (`s.flex()`).
#[must_use]
#[derive(Debug, Clone, Default)]
pub struct FlexBuilder {
    direction: Option<FlexDirection>,
    justify: Option<Justify>,
    align: Option<Align>,
    wrap: bool,
    parts: LayoutParts,
    children: Vec<Node>,
}

impl FlexBuilder {
    /// An empty flex row.
    pub fn new() -> Self {
        Self::default()
    }

    /// Main axis (default `row`).
    pub fn direction(mut self, dir: FlexDirection) -> Self {
        self.direction = Some(dir);
        self
    }

    /// Main-axis distribution.
    pub fn justify(mut self, justify: Justify) -> Self {
        self.justify = Some(justify);
        self
    }

    /// Cross-axis alignment.
    pub fn align(mut self, align: Align) -> Self {
        self.align = Some(align);
        self
    }

    /// Lets children wrap onto new lines.
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }
}

layout_setters!(FlexBuilder, gap);

impl IntoNode for FlexBuilder {
    fn into_node(self) -> Node {
        let mut embedded = Embedded::default();
        let mut opts = Map::new();
        let direction = self.direction.unwrap_or(FlexDirection::Row);
        opts.insert("direction".into(), direction.as_str().into());
        opts.insert("children".into(), embedded.list(self.children));
        if let Some(justify) = self.justify {
            opts.insert("justify".into(), justify.as_str().into());
        }
        if let Some(align) = self.align {
            opts.insert("align".into(), align.as_str().into());
        }
        if let Some(gap) = self.parts.gap {
            opts.insert("gap".into(), Value::Number(gap.into()));
        }
        if self.wrap {
            opts.insert("wrap".into(), Value::Bool(true));
        }
        self.parts.apply_placement(&mut opts);
        Node::with_parts("flex", opts, None, Map::new()).with_embedded(embedded)
    }
}

/// Titled section (`s.section()`).
#[must_use]
#[derive(Debug, Clone, Default)]
pub struct SectionBuilder {
    title: Option<String>,
    description: Option<String>,
    icon: Option<Icon>,
    aside: Option<Node>,
    collapsible: bool,
    collapsed: bool,
    columns: Option<ColumnsSpec>,
    url: Option<String>,
    open_url_in_new_tab: bool,
    actions: Vec<Node>,
    variant: Option<SectionVariant>,
    parts: LayoutParts,
    children: Vec<Node>,
}

impl SectionBuilder {
    /// An untitled, empty section.
    pub fn new() -> Self {
        Self::default()
    }

    /// Heading.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Text under the heading.
    pub fn description(mut self, desc: impl Into<String>) -> Self {
        self.description = Some(desc.into());
        self
    }

    /// Heading icon, left of the title.
    pub fn icon(self, name: impl Into<String>) -> Self {
        self.icon_pos(name, IconPosition::Left)
    }

    /// Heading icon at `position`.
    pub fn icon_pos(mut self, name: impl Into<String>, position: IconPosition) -> Self {
        self.icon = Some(Icon::new(name, position));
        self
    }

    /// Content beside the heading.
    pub fn aside(mut self, node: impl IntoNode) -> Self {
        self.aside = Some(node.into_node());
        self
    }

    /// Lets the user fold the section.
    pub fn collapsible(mut self) -> Self {
        self.collapsible = true;
        self
    }

    /// Starts folded.
    pub fn collapsed(mut self) -> Self {
        self.collapsed = true;
        self
    }

    /// Lays the children out in a grid.
    pub fn columns(mut self, cols: impl Into<ColumnsSpec>) -> Self {
        self.columns = Some(cols.into());
        self
    }

    /// Makes the heading a link.
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    /// Opens the heading link in a new tab.
    pub fn open_url_in_new_tab(mut self) -> Self {
        self.open_url_in_new_tab = true;
        self
    }

    /// Header actions.
    pub fn actions(mut self, actions: impl IntoNodes) -> Self {
        self.actions = actions.into_nodes();
        self
    }

    /// Visual variant.
    pub fn variant(mut self, variant: SectionVariant) -> Self {
        self.variant = Some(variant);
        self
    }
}

layout_setters!(SectionBuilder);

impl IntoNode for SectionBuilder {
    fn into_node(self) -> Node {
        let mut embedded = Embedded::default();
        let mut opts = Map::new();
        if let Some(title) = self.title {
            opts.insert("title".into(), Value::String(title));
        }
        if let Some(desc) = self.description {
            opts.insert("description".into(), Value::String(desc));
        }
        if let Some(icon) = self.icon {
            opts.insert("icon".into(), icon.to_value());
        }
        if let Some(aside) = self.aside.and_then(|a| embedded.one(a)) {
            opts.insert("aside".into(), aside);
        }
        if self.collapsible {
            opts.insert("collapsible".into(), Value::Bool(true));
        }
        if self.collapsed {
            opts.insert("collapsed".into(), Value::Bool(true));
        }
        if let Some(cols) = self.columns {
            opts.insert("columns".into(), cols.to_value());
        }
        if let Some(url) = self.url {
            opts.insert("url".into(), Value::String(url));
        }
        if self.open_url_in_new_tab {
            opts.insert("newTab".into(), Value::Bool(true));
        }
        if !self.actions.is_empty() {
            opts.insert("actions".into(), embedded.list(self.actions));
        }
        if let Some(variant) = self.variant {
            opts.insert("variant".into(), variant.as_str().into());
        }
        self.parts.apply_placement(&mut opts);
        opts.insert("children".into(), embedded.list(self.children));
        Node::with_parts("section", opts, None, Map::new()).with_embedded(embedded)
    }
}

/// Collapsible panel (`s.collapsible(label)`).
#[must_use]
#[derive(Debug, Clone)]
pub struct CollapsibleBuilder {
    label: String,
    collapsed: bool,
    children: Vec<Node>,
}

impl CollapsibleBuilder {
    /// An open panel titled `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            collapsed: false,
            children: Vec::new(),
        }
    }

    /// Starts folded.
    pub fn collapsed(mut self) -> Self {
        self.collapsed = true;
        self
    }

    /// The panel's children.
    pub fn schema(mut self, children: impl IntoNodes) -> Self {
        self.children = children.into_nodes();
        self
    }
}

impl IntoNode for CollapsibleBuilder {
    fn into_node(self) -> Node {
        let mut opts = Map::new();
        opts.insert("collapsed".into(), Value::Bool(self.collapsed));
        opts.insert("label".into(), Value::String(self.label));
        container("collapsible", opts, self.children)
    }
}

/// One panel inside [`TabsBuilder`] (`s.tab(name, label)`).
#[must_use]
#[derive(Debug, Clone)]
pub struct TabPanel {
    name: String,
    label: String,
    body: Option<Node>,
    children: Vec<Node>,
    columns: Option<ColumnsSpec>,
    icon: Option<Icon>,
    badge: Option<String>,
    active: bool,
}

impl TabPanel {
    /// A tab keyed `name` (the URL value) and titled `label`.
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            body: None,
            children: Vec::new(),
            columns: None,
            icon: None,
            badge: None,
            active: false,
        }
    }

    /// One node as the whole body (instead of [`TabPanel::schema`]).
    pub fn body(mut self, node: impl IntoNode) -> Self {
        self.body = Some(node.into_node());
        self
    }

    /// The tab's children, stacked (or in a grid with [`TabPanel::columns`]).
    pub fn schema(mut self, children: impl IntoNodes) -> Self {
        self.children = children.into_nodes();
        self
    }

    /// Lays the children out in a grid.
    pub fn columns(mut self, cols: impl Into<ColumnsSpec>) -> Self {
        self.columns = Some(cols.into());
        self
    }

    /// Icon before the label.
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some(Icon::new(name, IconPosition::Left));
        self
    }

    /// Badge after the label.
    pub fn badge(mut self, badge: impl Into<String>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    /// Opens on this tab.
    pub fn active(mut self) -> Self {
        self.active = true;
        self
    }

    fn into_value(self, embedded: &mut Embedded) -> Value {
        let mut m = Map::new();
        m.insert("name".into(), Value::String(self.name));
        m.insert("label".into(), Value::String(self.label));
        let body = match (self.body, self.columns) {
            (Some(b), _) => b,
            (None, Some(cols)) => GridBuilder::new(cols).schema(self.children).into_node(),
            (None, None) => stack(self.children),
        };
        m.insert("body".into(), embedded.one(body).unwrap_or(Value::Null));
        if let Some(icon) = self.icon {
            m.insert("icon".into(), icon.to_value());
        }
        if let Some(badge) = self.badge {
            m.insert("badge".into(), Value::String(badge));
        }
        if self.active {
            m.insert("active".into(), Value::Bool(true));
        }
        Value::Object(m)
    }
}

/// Tabbed panels (`s.tabs()`).
#[must_use]
#[derive(Debug, Clone, Default)]
pub struct TabsBuilder {
    name: Option<String>,
    tabs: Vec<TabPanel>,
}

impl TabsBuilder {
    /// No tabs yet; add them with [`TabsBuilder::tab`] or [`TabsBuilder::tabs`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Keeps the active tab in the URL under `key` (the node's name).
    pub fn persist_in_url(mut self, key: impl Into<String>) -> Self {
        self.name = Some(key.into());
        self
    }

    /// Appends one tab.
    pub fn tab(mut self, tab: TabPanel) -> Self {
        self.tabs.push(tab);
        self
    }

    /// Appends tabs.
    pub fn tabs(mut self, tabs: impl IntoIterator<Item = TabPanel>) -> Self {
        self.tabs.extend(tabs);
        self
    }
}

impl IntoNode for TabsBuilder {
    fn into_node(self) -> Node {
        let mut embedded = Embedded::default();
        let list: Vec<Value> = self
            .tabs
            .into_iter()
            .map(|tab| tab.into_value(&mut embedded))
            .collect();
        let mut opts = Map::new();
        opts.insert("tabs".into(), Value::Array(list));
        Node::with_parts("tabs", opts, self.name, Map::new()).with_embedded(embedded)
    }
}

/// A container node whose `children` option holds `children`.
fn container(kind: &str, mut opts: Map<String, Value>, children: impl IntoNodes) -> Node {
    let mut embedded = Embedded::default();
    opts.insert("children".into(), embedded.list(children));
    Node::with_parts(kind, opts, None, Map::new()).with_embedded(embedded)
}

/// Vertical stack (short form of [`StackBuilder`]).
pub fn stack(children: impl IntoNodes) -> Node {
    container("stack", Map::new(), children)
}

/// Horizontal row (short form of [`RowBuilder`]).
pub fn row(children: impl IntoNodes) -> Node {
    container("row", Map::new(), children)
}

/// Side column.
pub fn aside(children: impl IntoNodes) -> Node {
    container("aside", Map::new(), children)
}

/// A group of actions rendered as buttons (default) or a dropdown.
pub fn action_group(
    label: impl Into<String>,
    actions: impl IntoNodes,
    style: Option<MenuStyle>,
) -> Node {
    let mut embedded = Embedded::default();
    let mut opts = Map::new();
    opts.insert("label".into(), Value::String(label.into()));
    opts.insert("children".into(), embedded.list(actions));
    if let Some(style) = style {
        opts.insert("as".into(), style.as_str().into());
    }
    Node::with_parts("actionGroup", opts, None, Map::new()).with_embedded(embedded)
}

/// A dropdown of actions.
pub fn dropdown(label: impl Into<String>, actions: impl IntoNodes) -> Node {
    action_group(label, actions, Some(MenuStyle::Dropdown))
}

/// A row of action buttons.
pub fn actions_row(actions: impl IntoNodes) -> Node {
    container("row", Map::new(), actions)
}

/// Action buttons laid out as a grid (`row` with `variant: grid`).
pub fn actions_grid(actions: impl IntoNodes) -> Node {
    let mut embedded = Embedded::default();
    let mut opts = Map::new();
    opts.insert("children".into(), embedded.list(actions));
    opts.insert("variant".into(), "grid".into());
    Node::with_parts("row", opts, None, Map::new()).with_embedded(embedded)
}

/// Navigation menu (chrome).
pub fn nav_menu() -> Node {
    Node::new("navMenu")
}

/// User menu (chrome), optionally with the locale picker.
pub fn user_menu(locales: Option<bool>) -> Node {
    let mut opts = Map::new();
    if let Some(l) = locales {
        opts.insert("locales".into(), Value::Bool(l));
    }
    Node::with_parts("userMenu", opts, None, Map::new())
}

/// Brand logo (chrome).
pub fn logo() -> Node {
    Node::new("logo")
}

/// Locale switcher (chrome).
pub fn locale_switcher(style: Option<MenuStyle>) -> Node {
    let mut opts = Map::new();
    if let Some(style) = style {
        opts.insert("variant".into(), style.as_str().into());
    }
    Node::with_parts("localeSwitcher", opts, None, Map::new())
}

/// Flexible space (chrome).
pub fn spacer() -> Node {
    Node::new("spacer")
}

/// Unsaved-changes indicator (chrome).
pub fn unsaved_indicator(label: Option<&str>) -> Node {
    let mut opts = Map::new();
    if let Some(l) = label {
        opts.insert("label".into(), Value::String(l.into()));
    }
    Node::with_parts("unsavedIndicator", opts, None, Map::new())
}

/// Notifications bell (chrome).
pub fn notifications() -> Node {
    Node::new("notifications")
}

/// Light/dark toggle (chrome).
pub fn theme_toggle() -> Node {
    Node::new("themeToggle")
}
