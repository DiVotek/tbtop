use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::cond::Cond;
use super::fields::FieldBuilder;
use super::node::{IntoNode, IntoNodes, Node, collect_children, icon_value};
use super::s::Registry;

pub type StatValueFn =
    Arc<dyn Fn(Map<String, Value>) -> Pin<Box<dyn Future<Output = Value> + Send>> + Send + Sync>;
pub type ChartQueryFn =
    Arc<dyn Fn(Map<String, Value>) -> Pin<Box<dyn Future<Output = Value> + Send>> + Send + Sync>;
pub type LiveRegionRenderFn = Arc<dyn Fn(&Map<String, Value>) -> Vec<Node> + Send + Sync>;

/// KPI tile (`stat`).
#[derive(Clone)]
pub struct Stat {
    pub label: String,
    static_value: Option<Value>,
    pub value_fn: Option<StatValueFn>,
    delta: Option<(String, String)>,
    url: Option<String>,
    icon: Option<(String, String)>,
    tooltip: Option<String>,
    params: Vec<FieldBuilder>,
    meta: Map<String, Value>,
    included: bool,
    pub(crate) registry: Option<Registry>,
}

impl std::fmt::Debug for Stat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stat").field("label", &self.label).finish()
    }
}

impl Stat {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            static_value: None,
            value_fn: None,
            delta: None,
            url: None,
            icon: None,
            tooltip: None,
            params: Vec::new(),
            meta: Map::new(),
            included: true,
            registry: None,
        }
    }

    pub fn value(mut self, val: impl Into<Value>) -> Self {
        self.static_value = Some(val.into());
        self
    }

    pub fn value_fn(
        mut self,
        f: impl Fn(&Map<String, Value>) -> Value + Send + Sync + 'static,
    ) -> Self {
        self.static_value = Some(f(&Map::new()));
        self.value_fn = Some(Arc::new(move |params| {
            let v = f(&params);
            Box::pin(async move { v })
        }));
        self
    }

    pub fn value_async<Fut>(
        mut self,
        f: impl Fn(Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Value> + Send + 'static,
    {
        self.value_fn = Some(Arc::new(move |params| Box::pin(f(params))));
        self
    }

    pub fn delta(mut self, text: impl Into<String>, direction: impl Into<String>) -> Self {
        self.delta = Some((text.into(), direction.into()));
        self
    }

    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some((name.into(), "left".into()));
        self
    }

    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    pub fn params(mut self, params: impl IntoIterator<Item = impl Into<FieldBuilder>>) -> Self {
        self.params = params.into_iter().map(Into::into).collect();
        self
    }

    pub fn hidden_if(mut self, cond: Cond) -> Self {
        self.meta.insert("hiddenIf".into(), cond.to_value());
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }
}

impl IntoNode for Stat {
    fn into_node(self) -> Node {
        if self.included
            && let Some(ref reg) = self.registry
        {
            reg.stats
                .write()
                .expect("stats lock")
                .insert(self.label.clone(), self.clone());
        }
        let mut opts = Map::new();
        opts.insert("label".into(), Value::String(self.label.clone()));
        let computed = self.static_value.unwrap_or(Value::Null);
        opts.insert("value".into(), computed);
        if let Some((text, dir)) = self.delta {
            let mut d = Map::new();
            d.insert("text".into(), Value::String(text));
            d.insert("direction".into(), Value::String(dir));
            opts.insert("delta".into(), Value::Object(d));
        }
        if let Some(u) = self.url {
            opts.insert("url".into(), Value::String(u));
        }
        if let Some((ic, pos)) = self.icon {
            opts.insert("icon".into(), icon_value(ic, &pos));
        }
        if let Some(tt) = self.tooltip {
            opts.insert("tooltip".into(), Value::String(tt));
        }
        if !self.params.is_empty() {
            opts.insert("params".into(), Value::Array(collect_children(self.params)));
        }
        if self.value_fn.is_some() {
            opts.insert("source".into(), Value::String(self.label));
        }
        Node::with_parts("stat", opts, None, self.meta).when(self.included)
    }
}

/// Chart widget (`chart:line`, `chart:bar`, `chart:area`, `chart:pie`, `chart:donut`).
#[derive(Clone)]
pub struct ChartBuilder {
    pub name: String,
    pub chart_type: String,
    opts: Map<String, Value>,
    pub query_fn: Option<ChartQueryFn>,
    params: Vec<FieldBuilder>,
    meta: Map<String, Value>,
    included: bool,
    pub(crate) registry: Option<Registry>,
}

impl std::fmt::Debug for ChartBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChartBuilder")
            .field("name", &self.name)
            .field("chart_type", &self.chart_type)
            .finish()
    }
}

impl ChartBuilder {
    pub fn new(
        name: impl Into<String>,
        chart_type: impl Into<String>,
        opts: Map<String, Value>,
    ) -> Self {
        Self {
            name: name.into(),
            chart_type: chart_type.into(),
            opts,
            query_fn: None,
            params: Vec::new(),
            meta: Map::new(),
            included: true,
            registry: None,
        }
    }

    pub fn x_key(mut self, key: impl Into<String>) -> Self {
        self.opts.insert("xKey".into(), Value::String(key.into()));
        self
    }

    pub fn series(mut self, data_key: impl Into<String>, label: impl Into<String>) -> Self {
        let entry = json!({
            "dataKey": data_key.into(),
            "label": label.into(),
        });
        self.push_series(entry);
        self
    }

    pub fn series_colored(
        mut self,
        data_key: impl Into<String>,
        label: impl Into<String>,
        color: impl Into<String>,
    ) -> Self {
        let entry = json!({
            "dataKey": data_key.into(),
            "label": label.into(),
            "color": color.into(),
        });
        self.push_series(entry);
        self
    }

    fn push_series(&mut self, entry: Value) {
        match self.opts.get_mut("series") {
            Some(Value::Array(arr)) => arr.push(entry),
            _ => {
                self.opts.insert("series".into(), Value::Array(vec![entry]));
            }
        }
    }

    pub fn query(
        mut self,
        f: impl Fn(&Map<String, Value>) -> Value + Send + Sync + 'static,
    ) -> Self {
        self.query_fn = Some(Arc::new(move |params| {
            let v = f(&params);
            Box::pin(async move { v })
        }));
        self
    }

    pub fn query_async<Fut>(
        mut self,
        f: impl Fn(Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Value> + Send + 'static,
    {
        self.query_fn = Some(Arc::new(move |params| Box::pin(f(params))));
        self
    }

    pub fn params(mut self, params: impl IntoIterator<Item = impl Into<FieldBuilder>>) -> Self {
        self.params = params.into_iter().map(Into::into).collect();
        self
    }

    pub fn hidden_if(mut self, cond: Cond) -> Self {
        self.meta.insert("hiddenIf".into(), cond.to_value());
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }
}

impl IntoNode for ChartBuilder {
    fn into_node(self) -> Node {
        if self.included
            && let Some(ref reg) = self.registry
        {
            reg.charts
                .write()
                .expect("charts lock")
                .insert(self.name.clone(), self.clone());
        }
        let mut opts = self.opts;
        if self.query_fn.is_some() {
            opts.insert("source".into(), Value::String(self.name.clone()));
        }
        if !self.params.is_empty() {
            opts.insert("params".into(), Value::Array(collect_children(self.params)));
        }
        opts.insert("type".into(), Value::String(self.chart_type.clone()));
        Node::with_parts(
            format!("chart:{}", self.chart_type),
            opts,
            Some(self.name),
            self.meta,
        )
        .when(self.included)
    }
}

/// One row in a [`ListBuilder`].
#[derive(Debug, Clone)]
pub struct ListItem {
    map: Map<String, Value>,
}

impl ListItem {
    pub fn new(title: impl Into<String>) -> Self {
        let mut map = Map::new();
        map.insert("title".into(), Value::String(title.into()));
        Self { map }
    }

    pub fn meta(mut self, text: impl Into<String>) -> Self {
        self.map.insert("meta".into(), Value::String(text.into()));
        self
    }

    pub fn color(mut self, color: impl Into<String>) -> Self {
        self.map.insert("color".into(), Value::String(color.into()));
        self
    }

    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.map.insert("url".into(), Value::String(url.into()));
        self
    }

    pub fn open_url_in_new_tab(mut self) -> Self {
        self.map.insert("newTab".into(), Value::Bool(true));
        self
    }

    pub fn to_value(self) -> Value {
        Value::Object(self.map)
    }
}

/// List widget (`list`).
#[derive(Debug, Clone)]
pub struct ListBuilder {
    pub name: String,
    items: Vec<ListItem>,
    included: bool,
}

impl ListBuilder {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            items: Vec::new(),
            included: true,
        }
    }

    pub fn items(mut self, items: impl IntoIterator<Item = ListItem>) -> Self {
        self.items = items.into_iter().collect();
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }
}

impl IntoNode for ListBuilder {
    fn into_node(self) -> Node {
        let mut opts = Map::new();
        opts.insert(
            "items".into(),
            Value::Array(self.items.into_iter().map(ListItem::to_value).collect()),
        );
        Node::with_parts("list", opts, Some(self.name), Map::new()).when(self.included)
    }
}

/// Server-rendered live region inside a form (`liveRegion`).
#[derive(Clone)]
pub struct LiveRegion {
    pub name: String,
    pub depends_on: Vec<String>,
    pub render_fn: Option<LiveRegionRenderFn>,
    included: bool,
    pub(crate) registry: Option<Registry>,
}

impl std::fmt::Debug for LiveRegion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveRegion")
            .field("name", &self.name)
            .field("depends_on", &self.depends_on)
            .finish()
    }
}

impl LiveRegion {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            depends_on: Vec::new(),
            render_fn: None,
            included: true,
            registry: None,
        }
    }

    pub fn depends_on(mut self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.depends_on = fields.into_iter().map(Into::into).collect();
        self
    }

    pub fn render<R>(mut self, f: impl Fn(&Map<String, Value>) -> R + Send + Sync + 'static) -> Self
    where
        R: IntoNodes,
    {
        self.render_fn = Some(Arc::new(move |deps| f(deps).into_nodes()));
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }

    pub fn render_nodes(&self, deps: &Map<String, Value>) -> Vec<Value> {
        let Some(ref f) = self.render_fn else {
            return Vec::new();
        };
        f(deps)
            .into_iter()
            .filter(Node::is_included)
            .map(|n| n.to_value())
            .collect()
    }

    pub fn materialize_with_record(self, record: &Map<String, Value>) -> Node {
        if self.included
            && let Some(ref reg) = self.registry
        {
            reg.live_regions
                .write()
                .expect("live_regions lock")
                .insert(self.name.clone(), self.clone());
        }
        let lr_snapshot = self.clone();
        let mut render_deps = Map::new();
        let mut initial_deps_wire = Map::new();
        for dep in &self.depends_on {
            if let Some(v) = record.get(dep) {
                render_deps.insert(dep.clone(), v.clone());
                let as_str = match v {
                    Value::String(s) => s.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
                initial_deps_wire.insert(dep.clone(), Value::String(as_str));
            }
        }
        let initial = self.render_nodes(&render_deps);
        let mut opts = Map::new();
        opts.insert(
            "dependsOn".into(),
            Value::Array(self.depends_on.into_iter().map(Value::String).collect()),
        );
        opts.insert("initialDeps".into(), Value::Object(initial_deps_wire));
        opts.insert("initial".into(), Value::Array(initial));
        let mut node =
            Node::with_parts("liveRegion", opts, Some(self.name), Map::new()).when(self.included);
        if node.is_included() {
            node.attached_live_regions.push(lr_snapshot);
        }
        node
    }
}

impl IntoNode for LiveRegion {
    fn into_node(self) -> Node {
        self.materialize_with_record(&Map::new())
    }
}
