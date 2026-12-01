use serde_json::{Map, Value};

use super::node::{ColumnsSpec, IntoNode, Node, collect_children, icon_value};

/// Common layout options shared by containers (`stack`, `row`, `grid`, `aside`, `collapsible`).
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
#[derive(Debug, Clone, Default)]
pub struct FlexOpts {
    pub direction: Option<String>,
    pub justify: Option<String>,
    pub align: Option<String>,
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

    pub fn direction(mut self, dir: impl Into<String>) -> Self {
        self.direction = Some(dir.into());
        self
    }

    pub fn justify(mut self, justify: impl Into<String>) -> Self {
        self.justify = Some(justify.into());
        self
    }

    pub fn align(mut self, align: impl Into<String>) -> Self {
        self.align = Some(align.into());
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
#[derive(Debug, Clone, Default)]
pub struct SectionOpts {
    pub title: Option<String>,
    pub description: Option<String>,
    pub icon: Option<(String, String)>,
    pub aside: Option<Node>,
    pub collapsible: Option<bool>,
    pub collapsed: Option<bool>,
    pub columns: Option<ColumnsSpec>,
    pub url: Option<String>,
    pub open_url_in_new_tab: bool,
    pub actions: Vec<Node>,
    pub variant: Option<String>,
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

    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some((name.into(), "left".into()));
        self
    }

    pub fn icon_pos(mut self, name: impl Into<String>, position: impl Into<String>) -> Self {
        self.icon = Some((name.into(), position.into()));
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

    pub fn actions(mut self, actions: impl IntoIterator<Item = impl IntoNode>) -> Self {
        self.actions = actions.into_iter().map(IntoNode::into_node).collect();
        self
    }

    pub fn variant(mut self, variant: impl Into<String>) -> Self {
        self.variant = Some(variant.into());
        self
    }

    pub fn col_span(mut self, span: impl Into<ColumnsSpec>) -> Self {
        self.col_span = Some(span.into());
        self
    }
}

/// One tab inside [`tabs`].
#[derive(Debug, Clone)]
pub struct TabSpec {
    pub name: String,
    pub label: String,
    pub body: Option<Node>,
    pub children: Vec<Node>,
    pub columns: Option<ColumnsSpec>,
    pub icon: Option<(String, String)>,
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

    pub fn children(mut self, children: impl IntoIterator<Item = impl IntoNode>) -> Self {
        self.children = children.into_iter().map(IntoNode::into_node).collect();
        self
    }

    pub fn columns(mut self, cols: impl Into<ColumnsSpec>) -> Self {
        self.columns = Some(cols.into());
        self
    }

    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some((name.into(), "left".into()));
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

    pub fn to_value(self) -> Value {
        let mut m = Map::new();
        m.insert("name".into(), Value::String(self.name));
        m.insert("label".into(), Value::String(self.label));
        let body = if let Some(b) = self.body {
            b.to_value()
        } else if let Some(cols) = self.columns {
            grid(cols, self.children).to_value()
        } else {
            stack(self.children).to_value()
        };
        m.insert("body".into(), body);
        if let Some((icon_name, pos)) = self.icon {
            m.insert("icon".into(), icon_value(icon_name, &pos));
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

pub fn stack(children: impl IntoIterator<Item = impl IntoNode>) -> Node {
    stack_with(children, LayoutOpts::default())
}

pub fn stack_with(children: impl IntoIterator<Item = impl IntoNode>, layout: LayoutOpts) -> Node {
    let mut opts = Map::new();
    apply_layout_opts(&mut opts, layout);
    opts.insert("children".into(), Value::Array(collect_children(children)));
    Node::with_parts("stack", opts, None, Map::new())
}

pub fn row(children: impl IntoIterator<Item = impl IntoNode>) -> Node {
    row_with(children, LayoutOpts::default())
}

pub fn row_with(children: impl IntoIterator<Item = impl IntoNode>, layout: LayoutOpts) -> Node {
    let mut opts = Map::new();
    apply_layout_opts(&mut opts, layout);
    opts.insert("children".into(), Value::Array(collect_children(children)));
    Node::with_parts("row", opts, None, Map::new())
}

pub fn flex(children: impl IntoIterator<Item = impl IntoNode>, flex_opts: FlexOpts) -> Node {
    let mut opts = Map::new();
    opts.insert(
        "direction".into(),
        Value::String(flex_opts.direction.unwrap_or_else(|| "row".into())),
    );
    opts.insert("children".into(), Value::Array(collect_children(children)));
    if let Some(justify) = flex_opts.justify {
        opts.insert("justify".into(), Value::String(justify));
    }
    if let Some(align) = flex_opts.align {
        opts.insert("align".into(), Value::String(align));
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
    Node::with_parts("flex", opts, None, Map::new())
}

pub fn grid(
    cols: impl Into<ColumnsSpec>,
    children: impl IntoIterator<Item = impl IntoNode>,
) -> Node {
    grid_with(cols, LayoutOpts::default(), children)
}

pub fn grid_with(
    cols: impl Into<ColumnsSpec>,
    layout: LayoutOpts,
    children: impl IntoIterator<Item = impl IntoNode>,
) -> Node {
    let mut opts = Map::new();
    opts.insert("cols".into(), cols.into().to_value());
    apply_layout_opts(&mut opts, layout);
    opts.insert("children".into(), Value::Array(collect_children(children)));
    Node::with_parts("grid", opts, None, Map::new())
}

pub fn section(
    section_opts: SectionOpts,
    children: impl IntoIterator<Item = impl IntoNode>,
) -> Node {
    let mut opts = Map::new();
    if let Some(title) = section_opts.title {
        opts.insert("title".into(), Value::String(title));
    }
    if let Some(desc) = section_opts.description {
        opts.insert("description".into(), Value::String(desc));
    }
    if let Some((icon_name, pos)) = section_opts.icon {
        opts.insert("icon".into(), icon_value(icon_name, &pos));
    }
    if let Some(aside_node) = section_opts.aside
        && aside_node.is_included()
    {
        opts.insert("aside".into(), aside_node.to_value());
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
        opts.insert(
            "actions".into(),
            Value::Array(collect_children(section_opts.actions)),
        );
    }
    if let Some(variant) = section_opts.variant {
        opts.insert("variant".into(), Value::String(variant));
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
    opts.insert("children".into(), Value::Array(collect_children(children)));
    Node::with_parts("section", opts, None, Map::new())
}

pub fn collapsible(
    label: impl Into<String>,
    collapsed: bool,
    children: impl IntoIterator<Item = impl IntoNode>,
) -> Node {
    let mut opts = Map::new();
    opts.insert("collapsed".into(), Value::Bool(collapsed));
    opts.insert("label".into(), Value::String(label.into()));
    opts.insert("children".into(), Value::Array(collect_children(children)));
    Node::with_parts("collapsible", opts, None, Map::new())
}

pub fn aside(children: impl IntoIterator<Item = impl IntoNode>) -> Node {
    let mut opts = Map::new();
    opts.insert("children".into(), Value::Array(collect_children(children)));
    Node::with_parts("aside", opts, None, Map::new())
}

pub fn tabs(tabs_list: impl IntoIterator<Item = TabSpec>, name: Option<&str>) -> Node {
    let mut opts = Map::new();
    opts.insert(
        "tabs".into(),
        Value::Array(tabs_list.into_iter().map(TabSpec::to_value).collect()),
    );
    Node::with_parts("tabs", opts, name.map(String::from), Map::new())
}

pub fn action_group(
    label: impl Into<String>,
    actions: impl IntoIterator<Item = impl IntoNode>,
    as_kind: Option<&str>,
) -> Node {
    let mut opts = Map::new();
    opts.insert("label".into(), Value::String(label.into()));
    opts.insert("children".into(), Value::Array(collect_children(actions)));
    if let Some(as_val) = as_kind {
        opts.insert("as".into(), Value::String(as_val.into()));
    }
    Node::with_parts("actionGroup", opts, None, Map::new())
}

pub fn dropdown(
    label: impl Into<String>,
    actions: impl IntoIterator<Item = impl IntoNode>,
) -> Node {
    action_group(label, actions, Some("dropdown"))
}

pub fn actions_row(
    actions: impl IntoIterator<Item = impl IntoNode>,
    variant: Option<&str>,
) -> Node {
    let mut opts = Map::new();
    opts.insert("children".into(), Value::Array(collect_children(actions)));
    if let Some(v) = variant {
        assert_eq!(
            v, "grid",
            "Invalid actionsRow variant \"{v}\". Allowed: grid."
        );
        opts.insert("variant".into(), Value::String(v.into()));
    }
    Node::with_parts("row", opts, None, Map::new())
}

pub fn nav_menu() -> Node {
    Node::new("navMenu")
}

pub fn user_menu(locales: Option<bool>) -> Node {
    let mut opts = Map::new();
    if let Some(l) = locales {
        opts.insert("locales".into(), Value::Bool(l));
    }
    Node::with_parts("userMenu", opts, None, Map::new())
}

pub fn logo() -> Node {
    Node::new("logo")
}

pub fn locale_switcher(variant: Option<&str>) -> Node {
    let mut opts = Map::new();
    if let Some(v) = variant {
        opts.insert("variant".into(), Value::String(v.into()));
    }
    Node::with_parts("localeSwitcher", opts, None, Map::new())
}

pub fn spacer() -> Node {
    Node::new("spacer")
}

pub fn unsaved_indicator(label: Option<&str>) -> Node {
    let mut opts = Map::new();
    if let Some(l) = label {
        opts.insert("label".into(), Value::String(l.into()));
    }
    Node::with_parts("unsavedIndicator", opts, None, Map::new())
}

pub fn notifications() -> Node {
    Node::new("notifications")
}

pub fn theme_toggle() -> Node {
    Node::new("themeToggle")
}
