//! `S`: the per-request authoring surface of the DSL.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, OnceLock, RwLock};

use serde_json::{Map, Value};

use crate::error::AdminError;

use super::action::{ActionBuilder, ActionCtx, RowCtx, export_action};
use super::blocks::{
    AlertBlock, DisplayImageBlock, DisplayKeyValueBlock, DisplayRichtextBlock, DisplayValueBlock,
    HtmlBlock, MarkdownBlock, TextBlock,
};
use super::callback::CallbackData;
use super::context::RenderContext;
use super::effects::Effects;
use super::enums::{ChartType, MenuStyle, Need, TextVariant};
use super::fields::{Dynamic, FieldBuilder, kind as fk};
use super::form::{FormBuilder, IntoFormChildren};
use super::layout::{
    self, CollapsibleBuilder, FlexBuilder, GridBuilder, RowBuilder, SectionBuilder, StackBuilder,
    TabPanel, TabsBuilder,
};
use super::node::{ColumnsSpec, IntoNode, IntoNodes, Node};
use super::table::TableBuilder;
use super::widgets::{ChartBuilder, ListBuilder, ListItem, LiveRegion, Stat};

/// The Tabletop DSL authoring surface (`S`), one instance per request.
///
/// `S` only carries the [`RenderContext`] (user, locale, gates). Builders keep their
/// server halves (handlers, queries) on the nodes they produce, and the endpoints find
/// them by walking the built page ([`crate::dsl::PageRegistry::collect`]).
#[derive(Debug, Clone, Default)]
pub struct S {
    /// The request's rendering and authorization context.
    pub ctx: RenderContext,
}

impl S {
    /// An authoring surface with a default context.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An authoring surface for the given request context.
    #[must_use]
    pub fn with_context(ctx: RenderContext) -> Self {
        Self { ctx }
    }

    // --- Layout & Chrome ---

    /// Vertical stack of `children` (short form; [`S::stack_layout`] takes options).
    pub fn stack(&self, children: impl IntoNodes) -> Node {
        layout::stack(children)
    }

    /// Vertical stack builder: `.gap(..)`, `.class(..)`, `.schema(children)`.
    pub fn stack_layout(&self) -> StackBuilder {
        StackBuilder::new()
    }

    /// Horizontal row of `children` (short form; [`S::row_layout`] takes options).
    pub fn row(&self, children: impl IntoNodes) -> Node {
        layout::row(children)
    }

    /// Horizontal row builder: `.gap(..)`, `.class(..)`, `.schema(children)`.
    pub fn row_layout(&self) -> RowBuilder {
        RowBuilder::new()
    }

    /// Flexbox container: `.direction(..)`, `.justify(..)`, `.schema(children)`.
    pub fn flex(&self) -> FlexBuilder {
        FlexBuilder::new()
    }

    /// Grid with `cols` columns: `.gap(..)`, `.schema(children)`.
    pub fn grid(&self, cols: impl Into<ColumnsSpec>) -> GridBuilder {
        GridBuilder::new(cols)
    }

    /// Section: `.title(..)`, `.description(..)`, `.schema(children)`.
    pub fn section(&self) -> SectionBuilder {
        SectionBuilder::new()
    }

    /// Collapsible panel titled `label`: `.collapsed()`, `.schema(children)`.
    pub fn collapsible(&self, label: impl Into<String>) -> CollapsibleBuilder {
        CollapsibleBuilder::new(label)
    }

    /// Side column.
    pub fn aside(&self, children: impl IntoNodes) -> Node {
        layout::aside(children)
    }

    /// Tabbed panels: `.tab(s.tab(..))`, `.persist_in_url(..)`.
    pub fn tabs(&self) -> TabsBuilder {
        TabsBuilder::new()
    }

    /// One tab for [`S::tabs`]: `.schema(children)` or `.body(node)`.
    pub fn tab(&self, name: impl Into<String>, label: impl Into<String>) -> TabPanel {
        TabPanel::new(name, label)
    }

    pub fn action_group(&self, label: impl Into<String>, actions: impl IntoNodes) -> Node {
        layout::action_group(label, actions, None)
    }

    pub fn dropdown(&self, label: impl Into<String>, actions: impl IntoNodes) -> Node {
        layout::dropdown(label, actions)
    }

    pub fn actions_row(&self, actions: impl IntoNodes) -> Node {
        layout::actions_row(actions)
    }

    pub fn actions_grid(&self, actions: impl IntoNodes) -> Node {
        layout::actions_grid(actions)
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

    pub fn locale_switcher(&self, style: Option<MenuStyle>) -> Node {
        layout::locale_switcher(style)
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
        TextBlock::new(text).variant(TextVariant::Heading)
    }

    // --- Interactive builders ---

    pub fn form(&self, name: impl Into<String>, children: impl IntoFormChildren) -> FormBuilder {
        FormBuilder::new(name, children)
    }

    /// A table whose actions are gated with this request's context.
    pub fn table(&self, name: impl Into<String>) -> TableBuilder {
        let mut t = TableBuilder::new(name);
        t.ctx = Some(self.ctx.clone());
        t
    }

    /// A table over `#[model]` `M`: named after its table (`posts` for `Post`), reading
    /// `M::META`'s table, key, connection and columns ([`TableSource::model`]). The model is
    /// checked by the compiler, where `table("posts")` only fails at query time.
    ///
    /// [`TableSource::model`]: crate::server::TableSource::model
    #[cfg(any(feature = "database", test))]
    pub fn table_for<M: laravel::model::Model>(&self) -> TableBuilder {
        self.table(M::META.table)
            .source(crate::server::TableSource::model::<M>())
    }

    /// An action gated with this request's context.
    pub fn action(&self, name: impl Into<String>) -> ActionBuilder {
        ActionBuilder::new(name).inherit_ctx(Some(&self.ctx))
    }

    pub fn export_action(&self, filename: impl Into<String>) -> ActionBuilder {
        export_action(filename).inherit_ctx(Some(&self.ctx))
    }

    pub fn stat(&self, label: impl Into<String>) -> Stat {
        Stat::new(label)
    }

    pub fn chart(
        &self,
        name: impl Into<String>,
        chart_type: ChartType,
        opts: Map<String, Value>,
    ) -> ChartBuilder {
        ChartBuilder::new(name, chart_type, opts)
    }

    pub fn line_chart(&self, name: impl Into<String>) -> ChartBuilder {
        self.chart(name, ChartType::Line, Map::new())
    }

    pub fn bar_chart(&self, name: impl Into<String>) -> ChartBuilder {
        self.chart(name, ChartType::Bar, Map::new())
    }

    pub fn area_chart(&self, name: impl Into<String>) -> ChartBuilder {
        self.chart(name, ChartType::Area, Map::new())
    }

    pub fn pie_chart(&self, name: impl Into<String>) -> ChartBuilder {
        self.chart(name, ChartType::Pie, Map::new())
    }

    pub fn donut_chart(&self, name: impl Into<String>) -> ChartBuilder {
        self.chart(name, ChartType::Donut, Map::new())
    }

    pub fn list(&self, name: impl Into<String>) -> ListBuilder {
        ListBuilder::new(name)
    }

    pub fn list_item(&self, title: impl Into<String>) -> ListItem {
        ListItem::new(title)
    }

    pub fn live_region(&self, name: impl Into<String>) -> LiveRegion {
        LiveRegion::new(name)
    }

    // --- CRUD Modal Helpers ---

    /// Prebuilt modal edit action (`EditAction`).
    ///
    /// `load_using` fills the form from the clicked row; `save_using` gets the row and the
    /// validated form.
    pub fn edit_action<Form, Row, LoadFut, SaveFut>(
        &self,
        mut form: FormBuilder,
        title: impl Into<String>,
        load_using: impl Fn(RowCtx<Row>) -> LoadFut + Send + Sync + 'static,
        save_using: impl Fn(ActionCtx<Form, Row>) -> SaveFut + Send + Sync + 'static,
    ) -> ActionBuilder
    where
        Form: CallbackData,
        Row: CallbackData,
        LoadFut: Future<Output = Result<Value, AdminError>> + Send + 'static,
        SaveFut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        let save_btn = self
            .action("editSave")
            .label("Save")
            .color("primary")
            .handle(save_using, [Need::Row, Need::Form]);
        let cancel_btn = self
            .action("editCancel")
            .label("Cancel")
            .on_click(|_| async { Ok(Effects::new().close_modal()) });
        form.push_child(self.actions_row([save_btn, cancel_btn]));
        self.action("edit")
            .label("Edit")
            .modal(title, Some(form.into_node()), None)
            .query(load_using, [Need::Row])
    }

    /// Prebuilt modal create action (`CreateAction`).
    pub fn create_action<Form, Fut>(
        &self,
        mut form: FormBuilder,
        store_using: impl Fn(ActionCtx<Form>) -> Fut + Send + Sync + 'static,
    ) -> ActionBuilder
    where
        Form: CallbackData,
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        let store_btn = self
            .action("createStore")
            .label("Create")
            .color("primary")
            .handle(store_using, [Need::Form]);
        let cancel_btn = self
            .action("createCancel")
            .label("Cancel")
            .on_click(|_| async { Ok(Effects::new().close_modal()) });
        form.push_child(self.actions_row([store_btn, cancel_btn]));
        self.action("create")
            .label("Create")
            .modal("Create record", Some(form.into_node()), None)
    }

    /// Prebuilt modal view action (`ViewAction`).
    pub fn view_action<Row, Fut>(
        &self,
        content: Node,
        load_using: impl Fn(RowCtx<Row>) -> Fut + Send + Sync + 'static,
    ) -> ActionBuilder
    where
        Row: CallbackData,
        Fut: Future<Output = Result<Value, AdminError>> + Send + 'static,
    {
        let close_btn = self
            .action("viewClose")
            .label("Close")
            .on_click(|_| async { Ok(Effects::new().close_modal()) });
        let body = self.stack([content, self.actions_row([close_btn])]);
        self.action("view")
            .label("View")
            .modal("View record", Some(body), None)
            .query(load_using, [Need::Row])
    }

    // --- All 26 wire field kinds ---

    /// `text` field.
    pub fn text(&self, name: impl Into<String>) -> FieldBuilder<fk::Text> {
        FieldBuilder::new(name)
    }

    /// `textarea` field.
    pub fn textarea(&self, name: impl Into<String>) -> FieldBuilder<fk::Textarea> {
        FieldBuilder::new(name)
    }

    /// `password` field.
    pub fn password(&self, name: impl Into<String>) -> FieldBuilder<fk::Password> {
        FieldBuilder::new(name)
    }

    /// `otp` field.
    pub fn otp(&self, name: impl Into<String>) -> FieldBuilder<fk::Otp> {
        FieldBuilder::new(name)
    }

    /// `number` field.
    pub fn number(&self, name: impl Into<String>) -> FieldBuilder<fk::Number> {
        FieldBuilder::new(name)
    }

    /// `date` field.
    pub fn date(&self, name: impl Into<String>) -> FieldBuilder<fk::Date> {
        FieldBuilder::new(name)
    }

    /// `datetime` field.
    pub fn datetime(&self, name: impl Into<String>) -> FieldBuilder<fk::DateTime> {
        FieldBuilder::new(name)
    }

    /// `time` field.
    pub fn time(&self, name: impl Into<String>) -> FieldBuilder<fk::Time> {
        FieldBuilder::new(name)
    }

    /// `daterange` field.
    pub fn daterange(&self, name: impl Into<String>) -> FieldBuilder<fk::DateRange> {
        FieldBuilder::new(name)
    }

    /// `boolean` field.
    pub fn boolean(&self, name: impl Into<String>) -> FieldBuilder<fk::Boolean> {
        FieldBuilder::new(name)
    }

    /// `checkbox` field.
    pub fn checkbox(&self, name: impl Into<String>) -> FieldBuilder<fk::Checkbox> {
        FieldBuilder::new(name)
    }

    /// `checkboxlist` field.
    pub fn checkboxlist(&self, name: impl Into<String>) -> FieldBuilder<fk::CheckboxList> {
        FieldBuilder::new(name)
    }

    /// `radio` field.
    pub fn radio(&self, name: impl Into<String>) -> FieldBuilder<fk::Radio> {
        FieldBuilder::new(name)
    }

    /// `togglebuttons` field.
    pub fn togglebuttons(&self, name: impl Into<String>) -> FieldBuilder<fk::ToggleButtons> {
        FieldBuilder::new(name)
    }

    /// `slider` field.
    pub fn slider(&self, name: impl Into<String>) -> FieldBuilder<fk::Slider> {
        FieldBuilder::new(name)
    }

    /// `select` field.
    pub fn select(&self, name: impl Into<String>) -> FieldBuilder<fk::Select> {
        FieldBuilder::new(name)
    }

    /// `tags` field.
    pub fn tags(&self, name: impl Into<String>) -> FieldBuilder<fk::Tags> {
        FieldBuilder::new(name)
    }

    /// `colorpicker` field.
    pub fn colorpicker(&self, name: impl Into<String>) -> FieldBuilder<fk::ColorPicker> {
        FieldBuilder::new(name)
    }

    /// `keyvalue` field.
    pub fn keyvalue(&self, name: impl Into<String>) -> FieldBuilder<fk::KeyValue> {
        FieldBuilder::new(name)
    }

    /// `slug` field.
    pub fn slug(&self, name: impl Into<String>) -> FieldBuilder<fk::Slug> {
        FieldBuilder::new(name)
    }

    /// `upload` field.
    pub fn upload(&self, name: impl Into<String>) -> FieldBuilder<fk::Upload> {
        FieldBuilder::new(name)
    }

    /// `media` field.
    pub fn media(&self, name: impl Into<String>) -> FieldBuilder<fk::Media> {
        FieldBuilder::new(name)
    }

    /// `relation` field.
    pub fn relation(&self, name: impl Into<String>) -> FieldBuilder<fk::Relation> {
        FieldBuilder::new(name)
    }

    /// `repeater` field.
    pub fn repeater(&self, name: impl Into<String>) -> FieldBuilder<fk::Repeater> {
        FieldBuilder::new(name)
    }

    /// `richtext` field.
    pub fn richtext(&self, name: impl Into<String>) -> FieldBuilder<fk::Richtext> {
        FieldBuilder::new(name)
    }

    /// `in` filter (filter bars only).
    pub fn in_filter(&self, name: impl Into<String>) -> FieldBuilder<fk::InFilter> {
        FieldBuilder::new(name)
    }

    /// Registers a custom field factory globally (mirror of PHP `S::register()`),
    /// paired with `defineFieldClient` / `registerBlock` on the React client.
    ///
    /// # Panics
    /// When the process-wide factory table's lock is poisoned.
    pub fn register_field(
        kind: impl Into<String>,
        factory: impl Fn(&str) -> FieldBuilder<Dynamic> + Send + Sync + 'static,
    ) {
        custom_field_registry()
            .write()
            .expect("custom field registry lock")
            .insert(kind.into(), Arc::new(factory));
    }

    /// Instantiates a custom field registered via [`S::register_field`], or an untyped
    /// field of the given wire `kind`.
    ///
    /// # Panics
    /// When the process-wide factory table's lock is poisoned.
    pub fn custom_field(&self, kind: impl Into<String>, name: impl Into<String>) -> FieldBuilder {
        let kind = kind.into();
        let name = name.into();
        let factory = custom_field_registry()
            .read()
            .expect("custom field registry lock")
            .get(&kind)
            .cloned();
        match factory {
            Some(factory) => factory(&name),
            None => FieldBuilder::custom(kind, name),
        }
    }

    /// Emits a custom block node for consumer-registered client blocks (`registerBlock`).
    pub fn custom_block(&self, kind: impl Into<String>, options: Map<String, Value>) -> Node {
        Node::new(kind).with_options(options)
    }
}

type CustomFieldFactory = Arc<dyn Fn(&str) -> FieldBuilder + Send + Sync>;

/// Process-wide table of custom field factories (like PHP's static `S::register`).
fn custom_field_registry() -> &'static RwLock<HashMap<String, CustomFieldFactory>> {
    static REGISTRY: OnceLock<RwLock<HashMap<String, CustomFieldFactory>>> = OnceLock::new();
    REGISTRY.get_or_init(|| RwLock::new(HashMap::new()))
}
