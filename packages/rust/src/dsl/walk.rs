//! The one structure walk (mirror of PHP `Dsl/StructureWalk.php`) and the
//! per-page index of interactive builders that HTTP endpoints resolve by name.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use super::action::ActionBuilder;
use super::fields::FieldBuilder;
use super::form::FormBuilder;
use super::node::Node;
use super::table::TableBuilder;
use super::widgets::{ChartBuilder, LiveRegion, Stat};

/// The server half of an interactive builder, kept on its node.
#[derive(Clone)]
pub(crate) enum Interactive {
    Form(Box<FormBuilder>),
    Table(Box<TableBuilder>),
    Action(Box<ActionBuilder>),
    Stat(Box<Stat>),
    Chart(Box<ChartBuilder>),
    Field(Box<FieldBuilder>),
    LiveRegion(Box<LiveRegion>),
}

/// Visits `node` and every node embedded below it, depth-first in document order.
pub(crate) fn walk<'a>(node: &'a Node, visit: &mut impl FnMut(&'a Node)) {
    visit(node);
    for child in &node.children {
        walk(child, visit);
    }
}

/// Visits the server halves under `node` that belong to the enclosing form:
/// the walk does not descend into a nested form.
pub(crate) fn form_members<'a>(node: &'a Node, visit: &mut impl FnMut(&'a Interactive)) {
    if let Some(interactive) = &node.interactive {
        visit(interactive);
        if matches!(interactive, Interactive::Form(_)) {
            return;
        }
    }
    for child in &node.children {
        form_members(child, visit);
    }
}

/// Interactive builders of one rendered page, indexed by name.
///
/// Built by walking the page tree once ([`PageRegistry::collect`]); the endpoints
/// (form submit, actions, tables, field options, live regions, stats, charts) look
/// their builder up here. The first builder with a given name wins.
#[derive(Clone, Default)]
pub struct PageRegistry {
    forms: HashMap<String, FormBuilder>,
    tables: HashMap<String, TableBuilder>,
    actions: HashMap<String, ActionBuilder>,
    stats: HashMap<String, Stat>,
    charts: HashMap<String, ChartBuilder>,
    fields: HashMap<String, FieldBuilder>,
    live_regions: HashMap<String, LiveRegion>,
}

fn insert_first<T: Clone>(map: &mut HashMap<String, T>, name: &str, item: &T) {
    if let Entry::Vacant(slot) = map.entry(name.to_string()) {
        slot.insert(item.clone());
    }
}

impl PageRegistry {
    /// Walks a built page and indexes its interactive builders.
    ///
    /// Fields are indexed only through their form (including repeater item fields):
    /// stat/chart params and table filters are resolved through their owner.
    #[must_use]
    pub fn collect(root: &Node) -> Self {
        let mut reg = Self::default();
        walk(root, &mut |node| reg.index(node));
        reg
    }

    fn index(&mut self, node: &Node) {
        let Some(interactive) = &node.interactive else {
            return;
        };
        match interactive {
            Interactive::Form(form) => {
                insert_first(&mut self.forms, &form.name, form);
                for field in form.all_fields() {
                    insert_first(&mut self.fields, field.name(), field);
                    for nested in &field.nested_fields {
                        insert_first(&mut self.fields, nested.name(), nested);
                    }
                }
            }
            Interactive::Table(table) => {
                insert_first(&mut self.tables, &table.name, table);
                for filter in &table.filters {
                    insert_first(&mut self.fields, filter.name(), filter);
                }
            }
            Interactive::Action(action) => insert_first(&mut self.actions, &action.name, action),
            Interactive::Stat(stat) => insert_first(&mut self.stats, &stat.label, stat),
            Interactive::Chart(chart) => insert_first(&mut self.charts, &chart.name, chart),
            Interactive::LiveRegion(region) => {
                insert_first(&mut self.live_regions, &region.name, region);
            }
            Interactive::Field(_) => {}
        }
    }

    /// The form named `name`.
    #[must_use]
    pub fn form(&self, name: &str) -> Option<&FormBuilder> {
        self.forms.get(name)
    }

    /// Every form on the page.
    pub fn forms(&self) -> impl Iterator<Item = &FormBuilder> {
        self.forms.values()
    }

    /// The table named `name`.
    #[must_use]
    pub fn table(&self, name: &str) -> Option<&TableBuilder> {
        self.tables.get(name)
    }

    /// Every table on the page.
    pub fn tables(&self) -> impl Iterator<Item = &TableBuilder> {
        self.tables.values()
    }

    /// The action named `name` (including actions hidden by `authorize()`).
    #[must_use]
    pub fn action(&self, name: &str) -> Option<&ActionBuilder> {
        self.actions.get(name)
    }

    /// The stat labelled `label`.
    #[must_use]
    pub fn stat(&self, label: &str) -> Option<&Stat> {
        self.stats.get(label)
    }

    /// The chart named `name`.
    #[must_use]
    pub fn chart(&self, name: &str) -> Option<&ChartBuilder> {
        self.charts.get(name)
    }

    /// The form field named `name`.
    #[must_use]
    pub fn field(&self, name: &str) -> Option<&FieldBuilder> {
        self.fields.get(name)
    }

    /// The live region named `name`.
    #[must_use]
    pub fn live_region(&self, name: &str) -> Option<&LiveRegion> {
        self.live_regions.get(name)
    }
}

impl std::fmt::Debug for PageRegistry {
    // Builders hold closures; list the indexed names instead.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PageRegistry")
            .field("forms", &self.forms.keys().collect::<Vec<_>>())
            .field("tables", &self.tables.keys().collect::<Vec<_>>())
            .field("actions", &self.actions.keys().collect::<Vec<_>>())
            .field("stats", &self.stats.keys().collect::<Vec<_>>())
            .field("charts", &self.charts.keys().collect::<Vec<_>>())
            .field("fields", &self.fields.keys().collect::<Vec<_>>())
            .field(
                "live_regions",
                &self.live_regions.keys().collect::<Vec<_>>(),
            )
            .finish()
    }
}
