//! Tables (`table` nodes): columns, summaries, filter tabs, actions, and pagination.

use std::sync::Arc;

use serde_json::{Map, Value};

use super::action::ActionBuilder;
use super::context::RenderContext;
use super::enums::{FiltersLayout, SortDir};
use super::fields::FieldBuilder;
use super::node::{Embedded, IntoNode, Node, serialize_detached};
use super::walk::Interactive;
use crate::server::{QueryDriver, TableSource};

mod column;
mod related;
mod summary;
mod tab;

pub use column::{
    BooleanDisplay, Column, FormatFn, InlineSaveCtx, InlineSaveFn, Row, RowFn, RowTextFn,
};
pub use summary::{Summary, SummaryCustomFn, SummaryKind};
pub use tab::Tab;

/// Fluent builder for a `table` node.
#[must_use]
#[derive(Clone)]
pub struct TableBuilder {
    pub name: String,
    pub columns: Vec<Column>,
    pub searchable_fields: Vec<String>,
    pub filters: Vec<FieldBuilder>,
    pub tabs: Vec<Tab>,
    pub header_actions: Vec<ActionBuilder>,
    pub row_actions: Vec<ActionBuilder>,
    pub bulk_actions: Vec<ActionBuilder>,
    pub record_url_fn: Option<RowFn>,
    pub reorder_column: Option<String>,
    pub(crate) source: TableSource,
    pub(crate) driver: Option<Arc<dyn QueryDriver>>,
    pub(crate) groups_column: Option<String>,
    pub(crate) uses: Vec<String>,
    opts: Map<String, Value>,
    pagination_per_page: u64,
    pagination_options: Vec<u64>,
    pagination_simple: bool,
    filters_in: Option<FiltersLayout>,
    included: bool,
    pub(crate) ctx: Option<RenderContext>,
}

impl std::fmt::Debug for TableBuilder {
    // `record_url_fn` is a closure; show the wire-facing state.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TableBuilder")
            .field("name", &self.name)
            .field("source", &self.source)
            .field("columns", &self.columns)
            .field("filters", &self.filters)
            .field("tabs", &self.tabs)
            .field("opts", &self.opts)
            .field("included", &self.included)
            .finish_non_exhaustive()
    }
}

impl TableBuilder {
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            source: TableSource::named(name.clone()),
            driver: None,
            name,
            columns: Vec::new(),
            searchable_fields: Vec::new(),
            filters: Vec::new(),
            tabs: Vec::new(),
            header_actions: Vec::new(),
            row_actions: Vec::new(),
            bulk_actions: Vec::new(),
            record_url_fn: None,
            reorder_column: None,
            groups_column: None,
            uses: Vec::new(),
            opts: Map::new(),
            pagination_per_page: 25,
            pagination_options: vec![10, 25, 50, 100],
            pagination_simple: false,
            filters_in: None,
            included: true,
            ctx: None,
        }
    }

    /// The source the table's driver reads: a name (`"posts"`) or a [`TableSource`]
    /// (defaults to the table's name).
    pub fn source(mut self, source: impl Into<TableSource>) -> Self {
        self.source = source.into();
        self
    }

    /// Limits the table's source to the rows matching `condition` (soft deletes:
    /// `Post::deleted_at.is_null()`); see [`TableSource::scope`].
    #[cfg(any(feature = "database", test))]
    pub fn scope(mut self, condition: laravel::db::Condition) -> Self {
        self.source = self.source.scope(condition);
        self
    }

    /// Serves this table from `driver` instead of the panel's (`TabletopAdmin::driver`):
    /// listing, counts, summaries, inline edits, reorder and export all go through it.
    pub fn driver(mut self, driver: Arc<dyn QueryDriver>) -> Self {
        self.driver = Some(driver);
        self
    }

    /// The source the table's driver reads.
    #[must_use]
    pub fn table_source(&self) -> &TableSource {
        &self.source
    }

    /// The table's own driver, when [`driver`](Self::driver) set one.
    #[must_use]
    pub fn own_driver(&self) -> Option<&Arc<dyn QueryDriver>> {
        self.driver.as_ref()
    }

    pub fn columns(mut self, cols: impl IntoIterator<Item = Column>) -> Self {
        self.columns = cols.into_iter().collect();
        self
    }

    pub fn searchable(mut self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let list: Vec<String> = fields.into_iter().map(Into::into).collect();
        self.opts.insert(
            "searchable".into(),
            Value::Array(list.iter().cloned().map(Value::String).collect()),
        );
        self.searchable_fields = list;
        self
    }

    pub fn filters(mut self, filters: impl IntoIterator<Item = impl Into<FieldBuilder>>) -> Self {
        self.filters = filters.into_iter().map(Into::into).collect();
        self
    }

    pub fn defer_filters(mut self) -> Self {
        self.opts.insert("deferFilters".into(), Value::Bool(true));
        self
    }

    pub fn poll(mut self, seconds: u64) -> Self {
        assert!(seconds >= 5, "poll interval must be at least 5 seconds");
        self.opts
            .insert("poll".into(), Value::Number(seconds.into()));
        self
    }

    /// Where the filters render.
    pub fn filters_in(mut self, layout: FiltersLayout) -> Self {
        self.filters_in = Some(layout);
        self
    }

    pub fn filters_form_columns(mut self, cols: u64) -> Self {
        self.opts
            .insert("filtersFormColumns".into(), Value::Number(cols.into()));
        self
    }

    pub fn search_placeholder(mut self, text: impl Into<String>) -> Self {
        self.opts
            .insert("searchPlaceholder".into(), Value::String(text.into()));
        self
    }

    pub fn column_toggle(mut self, enabled: bool) -> Self {
        self.opts
            .insert("columnToggle".into(), Value::Bool(enabled));
        self
    }

    pub fn empty_state(
        mut self,
        heading: impl Into<String>,
        description: Option<&str>,
        icon: Option<&str>,
    ) -> Self {
        let mut m = Map::new();
        m.insert("heading".into(), Value::String(heading.into()));
        if let Some(d) = description {
            m.insert("description".into(), Value::String(d.into()));
        }
        if let Some(ic) = icon {
            m.insert("icon".into(), Value::String(ic.into()));
        }
        self.opts.insert("emptyState".into(), Value::Object(m));
        self
    }

    pub fn header_actions(mut self, actions: impl IntoIterator<Item = ActionBuilder>) -> Self {
        self.opts
            .insert("headerActions".into(), Value::Array(Vec::new()));
        self.header_actions = actions.into_iter().collect();
        self
    }

    pub fn record_url(
        mut self,
        f: impl Fn(&Map<String, Value>) -> Value + Send + Sync + 'static,
    ) -> Self {
        self.record_url_fn = Some(Arc::new(f));
        self.opts.insert("recordUrl".into(), Value::Bool(true));
        self
    }

    pub fn open_record_url_in_new_tab(mut self) -> Self {
        self.opts
            .insert("recordUrlNewTab".into(), Value::Bool(true));
        self
    }

    /// Sort applied when the request names none.
    pub fn default_sort(mut self, field: impl Into<String>, dir: SortDir) -> Self {
        let mut s = Map::new();
        s.insert("field".into(), Value::String(field.into()));
        s.insert("dir".into(), dir.as_str().into());
        self.opts.insert("defaultSort".into(), Value::Object(s));
        self
    }

    pub fn reorderable(mut self, column: impl Into<String>) -> Self {
        let col = column.into();
        let mut r = Map::new();
        r.insert("column".into(), Value::String(col.clone()));
        self.opts.insert("reorder".into(), Value::Object(r));
        self.reorder_column = Some(col);
        self
    }

    pub fn groups(mut self, column: impl Into<String>, collapsible: bool, collapsed: bool) -> Self {
        let column = column.into();
        let mut g = Map::new();
        g.insert("column".into(), Value::String(column.clone()));
        self.groups_column = Some(column);
        g.insert("collapsible".into(), Value::Bool(collapsible));
        g.insert("collapsed".into(), Value::Bool(collapsed));
        self.opts.insert("groups".into(), Value::Object(g));
        self
    }

    pub fn tabs(mut self, tabs: impl IntoIterator<Item = Tab>) -> Self {
        self.tabs = tabs.into_iter().collect();
        self
    }

    /// Set the row-click action name (must match an entry in `row_actions`).
    pub fn row_click(mut self, action_name: impl Into<String>) -> Self {
        self.opts
            .insert("rowClick".into(), Value::String(action_name.into()));
        self
    }

    pub fn row_actions(mut self, actions: impl IntoIterator<Item = ActionBuilder>) -> Self {
        self.opts
            .insert("rowActions".into(), Value::Array(Vec::new()));
        self.row_actions = actions.into_iter().collect();
        self
    }

    pub fn bulk_actions(mut self, actions: impl IntoIterator<Item = ActionBuilder>) -> Self {
        self.opts
            .insert("bulkActions".into(), Value::Array(Vec::new()));
        self.bulk_actions = actions.into_iter().collect();
        self
    }

    pub fn per_page(mut self, per_page: u64) -> Self {
        self.pagination_per_page = per_page;
        self
    }

    pub fn simple_pagination(mut self) -> Self {
        self.pagination_simple = true;
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }

    /// The [`TableBuilder::default_sort`] field and direction.
    #[must_use]
    pub fn default_sort_spec(&self) -> Option<(String, SortDir)> {
        let obj = self.opts.get("defaultSort")?.as_object()?;
        let field = obj.get("field")?.as_str()?.to_string();
        let dir = serde_json::from_value(obj.get("dir")?.clone()).ok()?;
        Some((field, dir))
    }

    pub fn default_per_page(&self) -> u64 {
        self.pagination_per_page
    }

    /// The page sizes the UI offers beside [`default_per_page`](Self::default_per_page).
    #[must_use]
    pub fn per_page_options(&self) -> &[u64] {
        &self.pagination_options
    }

    /// The columns the server lets through: not [`Column::hidden`], not gated out by
    /// [`Column::visible`]. Only these reach the wire, the rows, search, export and edits.
    pub fn visible_columns(&self) -> impl Iterator<Item = &Column> {
        self.columns.iter().filter(|c| c.is_visible())
    }

    /// The visible columns that carry a value: group parents give way to their children.
    pub fn value_columns(&self) -> impl Iterator<Item = &Column> {
        self.visible_columns()
            .flat_map(|c| match c.group_columns.is_empty() {
                true => std::slice::from_ref(c).iter(),
                false => c.group_columns.iter(),
            })
    }

    /// The visible columns and their group children: where per-row tooltips and
    /// descriptions live.
    pub fn meta_columns(&self) -> impl Iterator<Item = &Column> {
        self.visible_columns()
            .flat_map(|c| std::iter::once(c).chain(c.group_columns.iter()))
    }

    /// Row fields the table's own closures read (`record_url`, custom summaries), so the
    /// driver selects them; columns declare theirs with [`Column::uses`].
    pub fn uses(mut self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.uses.extend(fields.into_iter().map(Into::into));
        self
    }

    /// The row fields projecting this table reads: `key`, the visible value columns, the
    /// group column and every declared [`uses`](Self::uses) field — what a driver selects.
    #[must_use]
    pub fn selected_fields(&self, key: &str) -> Vec<String> {
        let mut fields = vec![key.to_string()];
        let mut add = |name: &str| {
            if !fields.iter().any(|f| f == name) {
                fields.push(name.to_string());
            }
        };
        self.value_columns().for_each(|c| add(&c.name));
        self.meta_columns()
            .flat_map(|c| &c.uses)
            .for_each(|f| add(f));
        self.groups_column().into_iter().for_each(&mut add);
        self.uses.iter().for_each(|f| add(f));
        fields
    }

    /// The related values the table's visible relation columns read, once per row key.
    #[must_use]
    pub fn related_fields(&self) -> Vec<crate::server::RelatedField> {
        let mut fields: Vec<crate::server::RelatedField> = Vec::new();
        for field in self.value_columns().filter_map(Column::related_field) {
            if !fields.iter().any(|f| f.key() == field.key()) {
                fields.push(field.clone());
            }
        }
        fields
    }

    /// The [`groups`](Self::groups) column the client partitions rows by.
    #[must_use]
    pub fn groups_column(&self) -> Option<&str> {
        self.groups_column.as_deref()
    }

    /// The table-wide search fields: [`searchable`](Self::searchable) plus every visible
    /// [`Column::searchable`] column (a searchable group searches all its children).
    #[must_use]
    pub fn search_fields(&self) -> Vec<String> {
        let mut fields = self.searchable_fields.clone();
        for col in self.visible_columns() {
            let names: Vec<&Column> = match col.group_columns.is_empty() {
                true => vec![col].into_iter().filter(|c| c.searchable).collect(),
                false if col.searchable => col.group_columns.iter().collect(),
                false => col.group_columns.iter().filter(|c| c.searchable).collect(),
            };
            for c in names {
                if !fields.contains(&c.name) {
                    fields.push(c.name.clone());
                }
            }
        }
        fields
    }
}

impl TableBuilder {
    /// The `pagination` option: `{perPage, options, simple?}`.
    fn pagination_value(&self) -> Value {
        let mut pagination = Map::new();
        pagination.insert(
            "perPage".into(),
            Value::Number(self.pagination_per_page.into()),
        );
        pagination.insert(
            "options".into(),
            Value::Array(
                self.pagination_options
                    .iter()
                    .map(|&n| Value::Number(n.into()))
                    .collect(),
            ),
        );
        if self.pagination_simple {
            pagination.insert("simple".into(), Value::Bool(true));
        }
        Value::Object(pagination)
    }
}

impl IntoNode for TableBuilder {
    fn into_node(mut self) -> Node {
        // The snapshot keeps its actions: the export endpoint reads them back from the registry.
        let snapshot = Interactive::Table(Box::new(self.clone()));
        let ctx = self.ctx.clone();
        let inherit = |actions: Vec<ActionBuilder>| -> Vec<Node> {
            actions
                .into_iter()
                .map(|a| a.inherit_ctx(ctx.as_ref()).into_node())
                .collect()
        };
        let header = inherit(std::mem::take(&mut self.header_actions));
        let row = inherit(std::mem::take(&mut self.row_actions));
        let bulk = inherit(std::mem::take(&mut self.bulk_actions));

        let pagination = self.pagination_value();
        let mut embedded = Embedded::default();
        let mut opts = self.opts;
        for (key, nodes) in [
            ("headerActions", header),
            ("rowActions", row),
            ("bulkActions", bulk),
        ] {
            if !opts.contains_key(key) {
                continue;
            }
            let list = embedded.values(nodes);
            if list.is_empty() {
                opts.shift_remove(key);
            } else {
                opts.insert(key.into(), Value::Array(list));
            }
        }
        if !self.filters.is_empty() {
            opts.insert(
                "filters".into(),
                Value::Array(serialize_detached(self.filters)),
            );
        }
        if let Some(layout) = self.filters_in {
            opts.insert("filtersIn".into(), layout.as_str().into());
        }
        if !self.tabs.is_empty() {
            opts.insert(
                "tabs".into(),
                Value::Array(self.tabs.iter().map(Tab::to_value).collect()),
            );
        }
        opts.insert("pagination".into(), pagination);
        opts.insert("name".into(), Value::String(self.name.clone()));
        opts.insert(
            "columns".into(),
            Value::Array(
                self.columns
                    .iter()
                    .filter(|c| c.is_visible())
                    .map(Column::to_value)
                    .collect(),
            ),
        );
        Node::with_parts("table", opts, Some(self.name), Map::new())
            .when(self.included)
            .with_interactive(snapshot)
            .with_embedded(embedded)
    }
}
