use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use serde_json::{Map, Value};

use super::action::{ActionBuilder, ActionCtx, ExportAction};
use super::blocks::{
    AlertBlock, DisplayImageBlock, DisplayKeyValueBlock, DisplayRichtextBlock, DisplayValueBlock,
    HtmlBlock, MarkdownBlock, TextBlock,
};
use super::context::RenderContext;
use super::effects::Effects;
use super::fields::FieldBuilder;
use super::form::{FormBuilder, FormChild, IntoFormChildren};
use super::layout::{self, FlexOpts, LayoutOpts, SectionOpts, TabSpec};
use super::node::{ColumnsSpec, IntoNode, IntoNodes, Node};
use super::table::TableBuilder;
use super::typed_fields::{Field, kind as fk};
use super::widgets::{ChartBuilder, ListBuilder, ListItem, LiveRegion, Stat};

/// Per-request registry of named interactive builders so HTTP endpoints can
/// resolve closures (`forms`, `tables`, `actions`, `stats`, `charts`, `fields`, `live_regions`)
/// without serializing them onto the wire.
#[derive(Clone, Default)]
pub struct Registry {
    pub forms: Arc<RwLock<HashMap<String, FormBuilder>>>,
    pub tables: Arc<RwLock<HashMap<String, TableBuilder>>>,
    pub actions: Arc<RwLock<HashMap<String, ActionBuilder>>>,
    pub stats: Arc<RwLock<HashMap<String, Stat>>>,
    pub charts: Arc<RwLock<HashMap<String, ChartBuilder>>>,
    pub fields: Arc<RwLock<HashMap<String, FieldBuilder>>>,
    pub live_regions: Arc<RwLock<HashMap<String, LiveRegion>>>,
}

impl std::fmt::Debug for Registry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registry")
            .field("forms", &self.forms.read().map(|m| m.len()).unwrap_or(0))
            .field("tables", &self.tables.read().map(|m| m.len()).unwrap_or(0))
            .field(
                "actions",
                &self.actions.read().map(|m| m.len()).unwrap_or(0),
            )
            .finish()
    }
}

/// The Tabletop DSL authoring surface (`S`), one instance per request.
#[derive(Clone, Default)]
pub struct S {
    pub registry: Registry,
    pub ctx: RenderContext,
}

impl std::fmt::Debug for S {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("S")
            .field("registry", &self.registry)
            .finish()
    }
}

impl S {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_context(ctx: RenderContext) -> Self {
        Self {
            registry: Registry::default(),
            ctx,
        }
    }

    /// Registers a finalized [`FormBuilder`] in the per-request registry and returns it.
    pub fn register_form(&self, form: FormBuilder) -> FormBuilder {
        for child in &form.children {
            match child {
                FormChild::Field(f) => {
                    self.registry
                        .fields
                        .write()
                        .expect("fields lock")
                        .insert(f.name.clone(), f.clone());
                }
                FormChild::LiveRegion(r) => {
                    self.registry
                        .live_regions
                        .write()
                        .expect("live_regions lock")
                        .insert(r.name.clone(), r.clone());
                }
                FormChild::Action(a) => {
                    self.registry
                        .actions
                        .write()
                        .expect("actions lock")
                        .insert(a.name.clone(), a.clone());
                }
                FormChild::Node(_) => {}
            }
        }
        self.registry
            .forms
            .write()
            .expect("forms lock")
            .insert(form.name.clone(), form.clone());
        form
    }

    /// Registers a finalized [`TableBuilder`] and its actions in the registry.
    pub fn register_table(&self, table: TableBuilder) -> TableBuilder {
        for a in table
            .header_actions
            .iter()
            .chain(table.row_actions.iter())
            .chain(table.bulk_actions.iter())
        {
            self.registry
                .actions
                .write()
                .expect("actions lock")
                .insert(a.name.clone(), a.clone());
        }
        self.registry
            .tables
            .write()
            .expect("tables lock")
            .insert(table.name.clone(), table.clone());
        table
    }

    /// Registers an [`ActionBuilder`] in the registry (checking `authorize` against `ctx`).
    pub fn register_action(&self, mut action: ActionBuilder) -> ActionBuilder {
        if let Some((ref ability, ref args)) = action.ability
            && !self.ctx.allows(ability, args)
        {
            action = action.when(false);
        }
        self.registry
            .actions
            .write()
            .expect("actions lock")
            .insert(action.name.clone(), action.clone());
        action
    }

    pub fn register_stat(&self, stat: Stat) -> Stat {
        self.registry
            .stats
            .write()
            .expect("stats lock")
            .insert(stat.label.clone(), stat.clone());
        stat
    }

    pub fn register_chart(&self, chart: ChartBuilder) -> ChartBuilder {
        self.registry
            .charts
            .write()
            .expect("charts lock")
            .insert(chart.name.clone(), chart.clone());
        chart
    }

    // --- Layout & Chrome ---

    pub fn stack(&self, children: impl IntoNodes) -> Node {
        layout::stack(children)
    }

    pub fn stack_with(&self, children: impl IntoNodes, opts: LayoutOpts) -> Node {
        layout::stack_with(children, opts)
    }

    pub fn row(&self, children: impl IntoNodes) -> Node {
        layout::row(children)
    }

    pub fn row_with(&self, children: impl IntoNodes, opts: LayoutOpts) -> Node {
        layout::row_with(children, opts)
    }

    pub fn flex(&self, children: impl IntoNodes, opts: FlexOpts) -> Node {
        layout::flex(children, opts)
    }

    pub fn grid(&self, cols: impl Into<ColumnsSpec>, children: impl IntoNodes) -> Node {
        layout::grid(cols, children)
    }

    pub fn section(&self, opts: SectionOpts, children: impl IntoNodes) -> Node {
        layout::section(opts, children)
    }

    pub fn collapsible(
        &self,
        label: impl Into<String>,
        collapsed: bool,
        children: impl IntoNodes,
    ) -> Node {
        layout::collapsible(label, collapsed, children)
    }

    pub fn aside(&self, children: impl IntoNodes) -> Node {
        layout::aside(children)
    }

    pub fn tabs(&self, tabs: impl IntoIterator<Item = TabSpec>, name: Option<&str>) -> Node {
        layout::tabs(tabs, name)
    }

    pub fn action_group(
        &self,
        label: impl Into<String>,
        actions: impl IntoIterator<Item = ActionBuilder>,
    ) -> Node {
        let registered: Vec<ActionBuilder> = actions
            .into_iter()
            .map(|a| self.register_action(a))
            .collect();
        layout::action_group(label, registered, None)
    }

    pub fn dropdown(
        &self,
        label: impl Into<String>,
        actions: impl IntoIterator<Item = ActionBuilder>,
    ) -> Node {
        let registered: Vec<ActionBuilder> = actions
            .into_iter()
            .map(|a| self.register_action(a))
            .collect();
        layout::dropdown(label, registered)
    }

    pub fn actions_row(&self, actions: impl IntoIterator<Item = ActionBuilder>) -> Node {
        let registered: Vec<ActionBuilder> = actions
            .into_iter()
            .map(|a| self.register_action(a))
            .collect();
        layout::actions_row(registered, None)
    }

    pub fn nav_menu(&self) -> Node {
        layout::nav_menu()
    }

    pub fn user_menu(&self, locales: Option<bool>) -> Node {
        layout::user_menu(locales)
    }

    pub fn logo(&self) -> Node {
        layout::logo()
    }

    pub fn locale_switcher(&self, variant: Option<&str>) -> Node {
        layout::locale_switcher(variant)
    }

    pub fn spacer(&self) -> Node {
        layout::spacer()
    }

    pub fn unsaved_indicator(&self, label: Option<&str>) -> Node {
        layout::unsaved_indicator(label)
    }

    pub fn notifications(&self) -> Node {
        layout::notifications()
    }

    pub fn theme_toggle(&self) -> Node {
        layout::theme_toggle()
    }

    // --- Display primitives ---

    pub fn display_text(&self, content: impl Into<String>) -> TextBlock {
        TextBlock::new(content)
    }

    pub fn display_html(&self, html: impl Into<String>) -> HtmlBlock {
        HtmlBlock::new(html)
    }

    pub fn markdown(&self, content: impl Into<String>) -> MarkdownBlock {
        MarkdownBlock::new(content)
    }

    pub fn display_divider(&self) -> Node {
        Node::new("displayDivider")
    }

    pub fn display_alert(&self, message: impl Into<String>) -> AlertBlock {
        AlertBlock::new(message)
    }

    pub fn display_value(&self, value: impl Into<Value>) -> DisplayValueBlock {
        DisplayValueBlock::new(value)
    }

    pub fn display_image(&self, src: impl Into<String>) -> DisplayImageBlock {
        DisplayImageBlock::new(src)
    }

    pub fn display_richtext(&self, state: Value) -> DisplayRichtextBlock {
        DisplayRichtextBlock::new(state)
    }

    pub fn display_key_value(
        &self,
        entries: impl IntoIterator<Item = (impl Into<String>, impl Into<Value>)>,
    ) -> DisplayKeyValueBlock {
        DisplayKeyValueBlock::new(entries)
    }

    /// Shorthand for `s.display_text(text).variant(TextVariant::Heading)`.
    pub fn heading(&self, text: impl Into<String>) -> TextBlock {
        TextBlock::new(text).variant("heading")
    }

    // --- Interactive builders ---

    pub fn form(&self, name: impl Into<String>, children: impl IntoFormChildren) -> FormBuilder {
        let mut f = FormBuilder::new(name, children);
        f.registry = Some(self.registry.clone());
        f
    }

    pub fn table(&self, name: impl Into<String>) -> TableBuilder {
        let mut t = TableBuilder::new(name);
        t.registry = Some(self.registry.clone());
        t.ctx = Some(self.ctx.clone());
        t
    }

    pub fn action(&self, name: impl Into<String>) -> ActionBuilder {
        let mut a = ActionBuilder::new(name);
        a.registry = Some(self.registry.clone());
        a.ctx = Some(self.ctx.clone());
        a
    }

    pub fn export_action(&self, filename: impl Into<String>) -> ActionBuilder {
        let mut a = ExportAction::make(filename);
        a.registry = Some(self.registry.clone());
        a.ctx = Some(self.ctx.clone());
        a
    }

    pub fn stat(&self, label: impl Into<String>) -> Stat {
        let mut st = Stat::new(label);
        st.registry = Some(self.registry.clone());
        st
    }

    pub fn chart(
        &self,
        name: impl Into<String>,
        chart_type: impl Into<String>,
        opts: Map<String, Value>,
    ) -> ChartBuilder {
        let mut c = ChartBuilder::new(name, chart_type, opts);
        c.registry = Some(self.registry.clone());
        c
    }

    pub fn line_chart(&self, name: impl Into<String>) -> ChartBuilder {
        self.chart(name, "line", Map::new())
    }

    pub fn bar_chart(&self, name: impl Into<String>) -> ChartBuilder {
        self.chart(name, "bar", Map::new())
    }

    pub fn area_chart(&self, name: impl Into<String>) -> ChartBuilder {
        self.chart(name, "area", Map::new())
    }

    pub fn pie_chart(&self, name: impl Into<String>) -> ChartBuilder {
        self.chart(name, "pie", Map::new())
    }

    pub fn donut_chart(&self, name: impl Into<String>) -> ChartBuilder {
        self.chart(name, "donut", Map::new())
    }

    pub fn list(&self, name: impl Into<String>) -> ListBuilder {
        ListBuilder::new(name)
    }

    pub fn list_item(&self, title: impl Into<String>) -> ListItem {
        ListItem::new(title)
    }

    pub fn live_region(&self, name: impl Into<String>) -> LiveRegion {
        let mut lr = LiveRegion::new(name);
        lr.registry = Some(self.registry.clone());
        lr
    }

    // --- CRUD Modal Helpers ---

    /// Prebuilt modal edit action (`EditAction`).
    pub fn edit_action(
        &self,
        mut form: FormBuilder,
        title: impl Into<String>,
        load_using: impl Fn(ActionCtx) -> Value + Send + Sync + 'static,
        save_using: impl Fn(ActionCtx) -> Effects + Send + Sync + 'static,
    ) -> ActionBuilder {
        let save_btn = self
            .action("editSave")
            .label("Save")
            .color("primary")
            .handle(save_using, ["row", "form"]);
        let cancel_btn = self
            .action("editCancel")
            .label("Cancel")
            .handle(|_| Effects::make().close_modal(), Vec::<&str>::new());
        form.push_child(self.actions_row([save_btn, cancel_btn]));
        let form = self.register_form(form);
        self.register_action(
            self.action("edit")
                .label("Edit")
                .modal(title, Some(form.into_node()), None)
                .query(load_using, ["row"]),
        )
    }

    /// Prebuilt modal create action (`CreateAction`).
    pub fn create_action(
        &self,
        mut form: FormBuilder,
        store_using: impl Fn(ActionCtx) -> Effects + Send + Sync + 'static,
    ) -> ActionBuilder {
        let store_btn = self
            .action("createStore")
            .label("Create")
            .color("primary")
            .handle(store_using, ["form"]);
        let cancel_btn = self
            .action("createCancel")
            .label("Cancel")
            .handle(|_| Effects::make().close_modal(), Vec::<&str>::new());
        form.push_child(self.actions_row([store_btn, cancel_btn]));
        let form = self.register_form(form);
        self.register_action(self.action("create").label("Create").modal(
            "Create record",
            Some(form.into_node()),
            None,
        ))
    }

    /// Prebuilt modal view action (`ViewAction`).
    pub fn view_action(
        &self,
        content: Node,
        load_using: impl Fn(ActionCtx) -> Value + Send + Sync + 'static,
    ) -> ActionBuilder {
        let close_btn = self
            .action("viewClose")
            .label("Close")
            .handle(|_| Effects::make().close_modal(), Vec::<&str>::new());
        let body = self.stack([content, self.actions_row([close_btn])]);
        self.register_action(
            self.action("view")
                .label("View")
                .modal("View record", Some(body), None)
                .query(load_using, ["row"]),
        )
    }

    // --- All 26 wire field kinds (phantom-typed Field<K>) ---

    pub fn text(&self, name: impl Into<String>) -> Field<fk::Text> {
        Field::from_builder(FieldBuilder::new("text", name))
    }

    pub fn textarea(&self, name: impl Into<String>) -> Field<fk::Textarea> {
        Field::from_builder(FieldBuilder::new("textarea", name))
    }

    pub fn password(&self, name: impl Into<String>) -> Field<fk::Password> {
        Field::from_builder(FieldBuilder::new("password", name))
    }

    pub fn otp(&self, name: impl Into<String>) -> Field<fk::Otp> {
        Field::from_builder(FieldBuilder::new("otp", name))
    }

    pub fn number(&self, name: impl Into<String>) -> Field<fk::Number> {
        Field::from_builder(FieldBuilder::new("number", name))
    }

    pub fn date(&self, name: impl Into<String>) -> Field<fk::Date> {
        Field::from_builder(FieldBuilder::new("date", name))
    }

    pub fn datetime(&self, name: impl Into<String>) -> Field<fk::DateTime> {
        Field::from_builder(FieldBuilder::new("datetime", name))
    }

    pub fn time(&self, name: impl Into<String>) -> Field<fk::Time> {
        Field::from_builder(FieldBuilder::new("time", name))
    }

    pub fn daterange(&self, name: impl Into<String>) -> Field<fk::DateRange> {
        Field::from_builder(FieldBuilder::new("daterange", name))
    }

    pub fn boolean(&self, name: impl Into<String>) -> Field<fk::Boolean> {
        Field::from_builder(FieldBuilder::new("boolean", name))
    }

    pub fn checkbox(&self, name: impl Into<String>) -> Field<fk::Checkbox> {
        Field::from_builder(FieldBuilder::new("checkbox", name))
    }

    pub fn checkboxlist(&self, name: impl Into<String>) -> Field<fk::CheckboxList> {
        Field::from_builder(FieldBuilder::new("checkboxlist", name))
    }

    pub fn radio(&self, name: impl Into<String>) -> Field<fk::Radio> {
        Field::from_builder(FieldBuilder::new("radio", name))
    }

    pub fn togglebuttons(&self, name: impl Into<String>) -> Field<fk::ToggleButtons> {
        Field::from_builder(FieldBuilder::new("togglebuttons", name))
    }

    pub fn slider(&self, name: impl Into<String>) -> Field<fk::Slider> {
        Field::from_builder(FieldBuilder::new("slider", name))
    }

    pub fn select(&self, name: impl Into<String>) -> Field<fk::Select> {
        Field::from_builder(FieldBuilder::new("select", name))
    }

    pub fn tags(&self, name: impl Into<String>) -> Field<fk::Tags> {
        Field::from_builder(FieldBuilder::new("tags", name))
    }

    pub fn colorpicker(&self, name: impl Into<String>) -> Field<fk::ColorPicker> {
        Field::from_builder(FieldBuilder::new("colorpicker", name))
    }

    pub fn keyvalue(&self, name: impl Into<String>) -> Field<fk::KeyValue> {
        Field::from_builder(FieldBuilder::new("keyvalue", name))
    }

    pub fn slug(&self, name: impl Into<String>) -> Field<fk::Slug> {
        Field::from_builder(FieldBuilder::new("slug", name))
    }

    pub fn upload(&self, name: impl Into<String>) -> Field<fk::Upload> {
        Field::from_builder(FieldBuilder::new("upload", name))
    }

    pub fn media(&self, name: impl Into<String>) -> Field<fk::Media> {
        Field::from_builder(FieldBuilder::new("media", name))
    }

    pub fn relation(&self, name: impl Into<String>) -> Field<fk::Relation> {
        Field::from_builder(FieldBuilder::new("relation", name))
    }

    pub fn repeater(&self, name: impl Into<String>) -> Field<fk::Repeater> {
        Field::from_builder(FieldBuilder::new("repeater", name))
    }

    pub fn richtext(&self, name: impl Into<String>) -> Field<fk::Richtext> {
        Field::from_builder(FieldBuilder::new("richtext", name))
    }

    pub fn in_filter(&self, name: impl Into<String>) -> Field<fk::InFilter> {
        Field::from_builder(FieldBuilder::new("in", name))
    }

    /// Registers a custom field factory globally (mirror of PHP `S::register()`),
    /// paired with `defineFieldClient` / `registerBlock` on the React client.
    pub fn register_field(
        kind: impl Into<String>,
        factory: impl Fn(&str) -> FieldBuilder + Send + Sync + 'static,
    ) {
        custom_field_registry()
            .write()
            .expect("custom field registry lock")
            .insert(kind.into(), Arc::new(factory));
    }

    /// Instantiates a custom field registered via [`S::register_field`], or falls back to
    /// a generic [`FieldBuilder`] of the given wire `kind`.
    pub fn custom_field(&self, kind: impl Into<String>, name: impl Into<String>) -> FieldBuilder {
        let kind_str = kind.into();
        let name_str = name.into();
        if let Some(factory) = custom_field_registry()
            .read()
            .expect("custom field registry lock")
            .get(&kind_str)
            .cloned()
        {
            return factory(&name_str);
        }
        FieldBuilder::new(kind_str, name_str)
    }

    /// Emits a custom block node for consumer-registered client blocks (`registerBlock`).
    pub fn custom_block(&self, kind: impl Into<String>, options: Map<String, Value>) -> Node {
        Node::new(kind).with_options(options)
    }
}

type CustomFieldFactory = Arc<dyn Fn(&str) -> FieldBuilder + Send + Sync>;

fn custom_field_registry() -> &'static RwLock<HashMap<String, CustomFieldFactory>> {
    static REGISTRY: std::sync::OnceLock<RwLock<HashMap<String, CustomFieldFactory>>> =
        std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| RwLock::new(HashMap::new()))
}
