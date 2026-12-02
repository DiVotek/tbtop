//! Layout containers (`stack`, `row`, `flex`, `grid`, `section`, `tabs`, ...) and chrome nodes.

use serde_json::{Map, Value};

use super::enums::{Align, FlexDirection, Justify, MenuStyle, SectionVariant};
use super::node::{ColumnsSpec, Embedded, Icon, IconPosition, IntoNode, IntoNodes, Node};

/// Common layout options shared by containers (`stack`, `row`, `grid`, `aside`, `collapsible`).
#[must_use]
#[derive(Debug, Clone, Default)]
pub struct LayoutOpts {
    pub class: Option<String>,
    pub gap: Option<u8>,
    pub col_span: Option<ColumnsSpec>,
    pub col_start: Option<ColumnsSpec>,
}

impl LayoutOpts {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn gap(mut self, gap: u8) -> Self {
        assert!(gap <= 12, "gap must be between 0 and 12");
        self.gap = Some(gap);
        self
    }

    pub fn class(mut self, class: impl Into<String>) -> Self {
        self.class = Some(class.into());
        self
    }

    pub fn col_span(mut self, span: impl Into<ColumnsSpec>) -> Self {
        self.col_span = Some(span.into());
        self
    }

    pub fn col_start(mut self, start: impl Into<ColumnsSpec>) -> Self {
        self.col_start = Some(start.into());
        self
    }
}

/// Options for [`flex`].
#[must_use]
#[derive(Debug, Clone, Default)]
pub struct FlexOpts {
    pub direction: Option<FlexDirection>,
    pub justify: Option<Justify>,
    pub align: Option<Align>,
    pub gap: Option<u8>,
    pub wrap: Option<bool>,
    pub class: Option<String>,
    pub col_span: Option<ColumnsSpec>,
    pub col_start: Option<ColumnsSpec>,
}

impl FlexOpts {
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

    pub fn gap(mut self, gap: u8) -> Self {
        assert!(gap <= 12, "gap must be between 0 and 12");
        self.gap = Some(gap);
        self
    }

    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = Some(wrap);
        self
    }

    pub fn class(mut self, class: impl Into<String>) -> Self {
        self.class = Some(class.into());
        self
    }
}

/// Options for [`section`].
#[must_use]
#[derive(Debug, Clone, Default)]
pub struct SectionOpts {
    pub title: Option<String>,
    pub description: Option<String>,
    pub icon: Option<Icon>,
    pub aside: Option<Node>,
    pub collapsible: Option<bool>,
    pub collapsed: Option<bool>,
    pub columns: Option<ColumnsSpec>,
    pub url: Option<String>,
    pub open_url_in_new_tab: bool,
    pub actions: Vec<Node>,
    pub variant: Option<SectionVariant>,
    pub class: Option<String>,
    pub col_span: Option<ColumnsSpec>,
    pub col_start: Option<ColumnsSpec>,
}

impl SectionOpts {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn description(mut self, desc: impl Into<String>) -> Self {
        self.description = Some(desc.into());
        self
    }

    pub fn icon(self, name: impl Into<String>) -> Self {
        self.icon_pos(name, IconPosition::Left)
    }

    pub fn icon_pos(mut self, name: impl Into<String>, position: IconPosition) -> Self {
        self.icon = Some(Icon::new(name, position));
        self
    }

    pub fn aside(mut self, node: impl IntoNode) -> Self {
        self.aside = Some(node.into_node());
        self
    }

    pub fn collapsible(mut self, collapsible: bool) -> Self {
        self.collapsible = Some(collapsible);
        self
    }

    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = Some(collapsed);
        self
    }

    pub fn columns(mut self, cols: impl Into<ColumnsSpec>) -> Self {
        self.columns = Some(cols.into());
        self
    }

    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    pub fn open_url_in_new_tab(mut self, new_tab: bool) -> Self {
        self.open_url_in_new_tab = new_tab;
        self
    }

    pub fn actions(mut self, actions: impl IntoNodes) -> Self {
        self.actions = actions.into_nodes();
        self
    }

    pub fn variant(mut self, variant: SectionVariant) -> Self {
        self.variant = Some(variant);
        self
    }

    pub fn col_span(mut self, span: impl Into<ColumnsSpec>) -> Self {
        self.col_span = Some(span.into());
        self
    }
}

/// One tab inside [`tabs`].
#[must_use]
#[derive(Debug, Clone)]
pub struct TabSpec {
    pub name: String,
    pub label: String,
    pub body: Option<Node>,
    pub children: Vec<Node>,
    pub columns: Option<ColumnsSpec>,
    pub icon: Option<Icon>,
    pub badge: Option<String>,
    pub active: bool,
}

impl TabSpec {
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

    pub fn body(mut self, node: impl IntoNode) -> Self {
        self.body = Some(node.into_node());
        self
    }

    pub fn children(mut self, children: impl IntoNodes) -> Self {
        self.children = children.into_nodes();
        self
    }

    pub fn columns(mut self, cols: impl Into<ColumnsSpec>) -> Self {
        self.columns = Some(cols.into());
        self
    }

    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some(Icon::new(name, IconPosition::Left));
        self
    }

    pub fn badge(mut self, badge: impl Into<String>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    fn into_value(self, embedded: &mut Embedded) -> Value {
        let mut m = Map::new();
        m.insert("name".into(), Value::String(self.name));
        m.insert("label".into(), Value::String(self.label));
        let body = match (self.body, self.columns) {
            (Some(b), _) => b,
            (None, Some(cols)) => grid(cols, self.children),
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

fn apply_layout_opts(opts: &mut Map<String, Value>, layout: LayoutOpts) {
    if let Some(gap) = layout.gap {
        opts.insert("gap".into(), Value::Number(gap.into()));
    }
    if let Some(class) = layout.class {
        opts.insert("class".into(), Value::String(class));
    }
    if let Some(span) = layout.col_span {
        opts.insert("colSpan".into(), span.to_value());
    }
    if let Some(start) = layout.col_start {
        opts.insert("colStart".into(), start.to_value());
    }
}

/// A container node whose `children` option holds `children`.
fn container(kind: &str, mut opts: Map<String, Value>, children: impl IntoNodes) -> Node {
    let mut embedded = Embedded::default();
    opts.insert("children".into(), embedded.list(children));
    Node::with_parts(kind, opts, None, Map::new()).with_embedded(embedded)
}

/// Vertical stack.
pub fn stack(children: impl IntoNodes) -> Node {
    stack_with(children, LayoutOpts::default())
}

/// Vertical stack with layout options.
pub fn stack_with(children: impl IntoNodes, layout: LayoutOpts) -> Node {
    let mut opts = Map::new();
    apply_layout_opts(&mut opts, layout);
    container("stack", opts, children)
}

/// Horizontal row.
pub fn row(children: impl IntoNodes) -> Node {
    row_with(children, LayoutOpts::default())
}

/// Horizontal row with layout options.
pub fn row_with(children: impl IntoNodes, layout: LayoutOpts) -> Node {
    let mut opts = Map::new();
    apply_layout_opts(&mut opts, layout);
    container("row", opts, children)
}

/// Flexbox container.
pub fn flex(children: impl IntoNodes, flex_opts: FlexOpts) -> Node {
    let mut embedded = Embedded::default();
    let mut opts = Map::new();
    let direction = flex_opts.direction.unwrap_or(FlexDirection::Row);
    opts.insert("direction".into(), direction.as_str().into());
    opts.insert("children".into(), embedded.list(children));
    if let Some(justify) = flex_opts.justify {
        opts.insert("justify".into(), justify.as_str().into());
    }
    if let Some(align) = flex_opts.align {
        opts.insert("align".into(), align.as_str().into());
    }
    if let Some(gap) = flex_opts.gap {
        opts.insert("gap".into(), Value::Number(gap.into()));
    }
    if let Some(wrap) = flex_opts.wrap {
        opts.insert("wrap".into(), Value::Bool(wrap));
    }
    if let Some(class) = flex_opts.class {
        opts.insert("class".into(), Value::String(class));
    }
    if let Some(span) = flex_opts.col_span {
        opts.insert("colSpan".into(), span.to_value());
    }
    if let Some(start) = flex_opts.col_start {
        opts.insert("colStart".into(), start.to_value());
    }
    Node::with_parts("flex", opts, None, Map::new()).with_embedded(embedded)
}

/// Grid with `cols` columns.
pub fn grid(cols: impl Into<ColumnsSpec>, children: impl IntoNodes) -> Node {
    grid_with(cols, LayoutOpts::default(), children)
}

/// Grid with layout options.
pub fn grid_with(
    cols: impl Into<ColumnsSpec>,
    layout: LayoutOpts,
    children: impl IntoNodes,
) -> Node {
    let mut opts = Map::new();
    opts.insert("cols".into(), cols.into().to_value());
    apply_layout_opts(&mut opts, layout);
    container("grid", opts, children)
}

/// Titled section.
pub fn section(section_opts: SectionOpts, children: impl IntoNodes) -> Node {
    let mut embedded = Embedded::default();
    let mut opts = Map::new();
    if let Some(title) = section_opts.title {
        opts.insert("title".into(), Value::String(title));
    }
    if let Some(desc) = section_opts.description {
        opts.insert("description".into(), Value::String(desc));
    }
    if let Some(icon) = section_opts.icon {
        opts.insert("icon".into(), icon.to_value());
    }
    if let Some(aside) = section_opts.aside.and_then(|a| embedded.one(a)) {
        opts.insert("aside".into(), aside);
    }
    if let Some(collapsible) = section_opts.collapsible {
        opts.insert("collapsible".into(), Value::Bool(collapsible));
    }
    if let Some(collapsed) = section_opts.collapsed {
        opts.insert("collapsed".into(), Value::Bool(collapsed));
    }
    if let Some(cols) = section_opts.columns {
        opts.insert("columns".into(), cols.to_value());
    }
    if let Some(url) = section_opts.url {
        opts.insert("url".into(), Value::String(url));
    }
    if section_opts.open_url_in_new_tab {
        opts.insert("newTab".into(), Value::Bool(true));
    }
    if !section_opts.actions.is_empty() {
        opts.insert("actions".into(), embedded.list(section_opts.actions));
    }
    if let Some(variant) = section_opts.variant {
        opts.insert("variant".into(), variant.as_str().into());
    }
    if let Some(class) = section_opts.class {
        opts.insert("class".into(), Value::String(class));
    }
    if let Some(span) = section_opts.col_span {
        opts.insert("colSpan".into(), span.to_value());
    }
    if let Some(start) = section_opts.col_start {
        opts.insert("colStart".into(), start.to_value());
    }
    opts.insert("children".into(), embedded.list(children));
    Node::with_parts("section", opts, None, Map::new()).with_embedded(embedded)
}

/// Collapsible panel.
pub fn collapsible(label: impl Into<String>, collapsed: bool, children: impl IntoNodes) -> Node {
    let mut opts = Map::new();
    opts.insert("collapsed".into(), Value::Bool(collapsed));
    opts.insert("label".into(), Value::String(label.into()));
    container("collapsible", opts, children)
}

/// Side column.
pub fn aside(children: impl IntoNodes) -> Node {
    container("aside", Map::new(), children)
}

/// Tabbed panels; `name` keeps the active tab in the URL.
pub fn tabs(tabs_list: impl IntoIterator<Item = TabSpec>, name: Option<&str>) -> Node {
    let mut embedded = Embedded::default();
    let list: Vec<Value> = tabs_list
        .into_iter()
        .map(|spec| spec.into_value(&mut embedded))
        .collect();
    let mut opts = Map::new();
    opts.insert("tabs".into(), Value::Array(list));
    Node::with_parts("tabs", opts, name.map(String::from), Map::new()).with_embedded(embedded)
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
