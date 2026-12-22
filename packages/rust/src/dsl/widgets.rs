//! Dashboard widgets (`stat`, `chart:*`, `list`) and form live regions.

use std::future::Future;
use std::sync::Arc;

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::error::AdminError;

use super::callback::{Callback, from_async};
use super::cond::Cond;
use super::enums::{ChartType, DeltaDirection, ListItemColor};
use super::fields::FieldBuilder;
use super::node::{Icon, IconPosition, IntoNode, IntoNodes, Node, serialize_detached};
use super::walk::Interactive;

/// Stat value endpoint: query params -> value.
pub type StatValueFn = Callback<Map<String, Value>, Value>;
/// Chart data endpoint: query params -> data.
pub type ChartQueryFn = Callback<Map<String, Value>, Value>;
/// Live region renderer: dependency values -> nodes. Synchronous because it also
/// runs while the page renders.
pub type LiveRegionRenderFn = Arc<dyn Fn(&Map<String, Value>) -> Vec<Node> + Send + Sync>;
/// Async live region renderer ([`LiveRegion::render_async`]): dependency values -> nodes.
pub type LiveRegionRenderAsyncFn = Callback<Map<String, Value>, Vec<Node>>;

/// KPI tile (`stat`).
#[must_use]
#[derive(Clone)]
pub struct Stat {
    pub label: String,
    static_value: Option<Value>,
    pub value_fn: Option<StatValueFn>,
    delta: Option<(String, DeltaDirection)>,
    url: Option<String>,
    icon: Option<Icon>,
    tooltip: Option<String>,
    params: Vec<FieldBuilder>,
    meta: Map<String, Value>,
    included: bool,
}

impl std::fmt::Debug for Stat {
    // `value_fn` is a closure.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stat")
            .field("label", &self.label)
            .field("static_value", &self.static_value)
            .field("delta", &self.delta)
            .field("url", &self.url)
            .field("included", &self.included)
            .finish_non_exhaustive()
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
        }
    }

    pub fn value(mut self, val: impl Into<Value>) -> Self {
        self.static_value = Some(val.into());
        self
    }

    /// Value fetched by the client from the data endpoint, with the query params. The tile
    /// renders [`value`](Self::value) (or nothing) until it arrives.
    pub fn value_fn<Fut>(
        mut self,
        f: impl Fn(Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<Value, AdminError>> + Send + 'static,
    {
        self.value_fn = Some(from_async(f));
        self
    }

    /// Trend text and direction.
    pub fn delta(mut self, text: impl Into<String>, direction: DeltaDirection) -> Self {
        self.delta = Some((text.into(), direction));
        self
    }

    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some(Icon::new(name, IconPosition::Left));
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
        self.meta.insert("hiddenIf".into(), cond.into_value());
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }

    /// The `value_fn` result for the params' defaults: the value a page renders with.
    /// `None` without a `value_fn`.
    pub(crate) async fn render_value(&self) -> Option<Result<Value, AdminError>> {
        let f = self.value_fn.as_ref()?;
        let defaults: Map<String, Value> = self
            .params
            .iter()
            .filter_map(|field| {
                let value = field.options.get("default")?;
                let value = match value {
                    Value::String(_) | Value::Null => value.clone(),
                    other => Value::String(other.to_string()),
                };
                Some((field.name().to_string(), value))
            })
            .collect();
        Some(f(defaults).await)
    }
}

impl IntoNode for Stat {
    fn into_node(self) -> Node {
        let snapshot = Interactive::Stat(Box::new(self.clone()));
        let mut opts = Map::new();
        opts.insert("label".into(), Value::String(self.label.clone()));
        let has_params = !self.params.is_empty();
        let computed = self.static_value.unwrap_or(Value::Null);
        opts.insert("value".into(), computed);
        if let Some((text, dir)) = self.delta {
            let mut d = Map::new();
            d.insert("text".into(), Value::String(text));
            d.insert("direction".into(), dir.as_str().into());
            opts.insert("delta".into(), Value::Object(d));
        }
        if let Some(u) = self.url {
            opts.insert("url".into(), Value::String(u));
        }
        if let Some(icon) = self.icon {
            opts.insert("icon".into(), icon.to_value());
        }
        if let Some(tt) = self.tooltip {
            opts.insert("tooltip".into(), Value::String(tt));
        }
        if !self.params.is_empty() {
            opts.insert(
                "params".into(),
                Value::Array(serialize_detached(self.params)),
            );
        }
        // As PHP: the page resolves the value when it renders; the client refetches it from
        // the data endpoint only when params change it.
        if self.value_fn.is_some() && has_params {
            opts.insert("source".into(), Value::String(self.label));
        }
        Node::with_parts("stat", opts, None, self.meta)
            .when(self.included)
            .with_interactive(snapshot)
    }
}

/// Chart widget (`chart:line`, `chart:bar`, `chart:area`, `chart:pie`, `chart:donut`).
#[must_use]
#[derive(Clone)]
pub struct ChartBuilder {
    pub name: String,
    pub chart_type: ChartType,
    opts: Map<String, Value>,
    pub query_fn: Option<ChartQueryFn>,
    params: Vec<FieldBuilder>,
    meta: Map<String, Value>,
    included: bool,
}

impl std::fmt::Debug for ChartBuilder {
    // `query_fn` is a closure.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChartBuilder")
            .field("name", &self.name)
            .field("chart_type", &self.chart_type)
            .field("opts", &self.opts)
            .field("included", &self.included)
            .finish_non_exhaustive()
    }
}

impl ChartBuilder {
    /// A chart with initial options (`data`, `series`, `xKey`, ...).
    pub fn new(name: impl Into<String>, chart_type: ChartType, opts: Map<String, Value>) -> Self {
        Self {
            name: name.into(),
            chart_type,
            opts,
            query_fn: None,
            params: Vec::new(),
            meta: Map::new(),
            included: true,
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

    /// Data for the data endpoint, from the query params.
    pub fn query<Fut>(
        mut self,
        f: impl Fn(Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<Value, AdminError>> + Send + 'static,
    {
        self.query_fn = Some(from_async(f));
        self
    }

    pub fn params(mut self, params: impl IntoIterator<Item = impl Into<FieldBuilder>>) -> Self {
        self.params = params.into_iter().map(Into::into).collect();
        self
    }

    pub fn hidden_if(mut self, cond: Cond) -> Self {
        self.meta.insert("hiddenIf".into(), cond.into_value());
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }
}

impl IntoNode for ChartBuilder {
    fn into_node(self) -> Node {
        let snapshot = Interactive::Chart(Box::new(self.clone()));
        let mut opts = self.opts;
        if self.query_fn.is_some() {
            opts.insert("source".into(), Value::String(self.name.clone()));
        }
        if !self.params.is_empty() {
            opts.insert(
                "params".into(),
                Value::Array(serialize_detached(self.params)),
            );
        }
        opts.insert("type".into(), self.chart_type.as_str().into());
        Node::with_parts(
            format!("chart:{}", self.chart_type),
            opts,
            Some(self.name),
            self.meta,
        )
        .when(self.included)
        .with_interactive(snapshot)
    }
}

/// One row in a [`ListBuilder`].
#[must_use]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListItem {
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    meta: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<ListItemColor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    new_tab: Option<bool>,
}

impl ListItem {
    /// A row titled `title`.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            meta: None,
            color: None,
            url: None,
            new_tab: None,
        }
    }

    /// Secondary text.
    pub fn meta(mut self, text: impl Into<String>) -> Self {
        self.meta = Some(text.into());
        self
    }

    /// Accent color.
    pub fn color(mut self, color: ListItemColor) -> Self {
        self.color = Some(color);
        self
    }

    /// Link target.
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    /// Opens the link in a new tab.
    pub fn open_url_in_new_tab(mut self) -> Self {
        self.new_tab = Some(true);
        self
    }
}

/// List widget (`list`).
#[must_use]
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
            serde_json::to_value(self.items).expect("ListItem serialization is infallible"),
        );
        Node::with_parts("list", opts, Some(self.name), Map::new()).when(self.included)
    }
}

/// Server-rendered live region inside a form (`liveRegion`).
#[must_use]
#[derive(Clone)]
pub struct LiveRegion {
    pub name: String,
    pub depends_on: Vec<String>,
    pub render_fn: Option<LiveRegionRenderFn>,
    render_async_fn: Option<LiveRegionRenderAsyncFn>,
    /// The record's dependency values the page renders an async region with.
    initial_deps: Map<String, Value>,
    included: bool,
}

impl std::fmt::Debug for LiveRegion {
    // `render_fn` is a closure.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveRegion")
            .field("name", &self.name)
            .field("depends_on", &self.depends_on)
            .field("included", &self.included)
            .finish_non_exhaustive()
    }
}

impl LiveRegion {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            depends_on: Vec::new(),
            render_fn: None,
            render_async_fn: None,
            initial_deps: Map::new(),
            included: true,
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
        self.render_async_fn = None;
        self
    }

    /// Renders with an async closure, for content that reads the database (PHP's
    /// `render(fn (array $deps) => ...)` querying a model). The page's first render awaits it
    /// with the form record's values; each dependency change re-runs it.
    pub fn render_async<R, Fut>(
        mut self,
        f: impl Fn(Map<String, Value>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        R: IntoNodes,
        Fut: Future<Output = Result<R, AdminError>> + Send + 'static,
    {
        let f = Arc::new(f);
        self.render_async_fn = Some(Arc::new(move |deps| {
            let fut = f(deps);
            Box::pin(async move { Ok(fut.await?.into_nodes()) })
        }));
        self.render_fn = None;
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }

    /// Renders the region for the given dependency values with its synchronous renderer
    /// (nothing for a [`render_async`](Self::render_async) region).
    #[must_use]
    pub fn render_nodes(&self, deps: &Map<String, Value>) -> Vec<Value> {
        let Some(ref f) = self.render_fn else {
            return Vec::new();
        };
        serialize_detached(f(deps))
    }

    /// Renders the region for the given dependency values, with whichever renderer it has.
    pub async fn render_for(&self, deps: Map<String, Value>) -> Result<Vec<Value>, AdminError> {
        match self.render_async_fn {
            Some(ref f) => Ok(serialize_detached(f(deps).await?)),
            None => Ok(self.render_nodes(&deps)),
        }
    }

    /// The first render of an async region, with the form record's values; `None` for a
    /// synchronous one (already rendered into the page).
    pub(crate) async fn initial_async(&self) -> Option<Result<Vec<Value>, AdminError>> {
        let f = self.render_async_fn.as_ref()?;
        let rendered = f(self.initial_deps.clone()).await;
        Some(rendered.map(serialize_detached))
    }

    pub(crate) fn materialize_with_record(mut self, record: &Map<String, Value>) -> Node {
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
        self.initial_deps = render_deps;
        let snapshot = Interactive::LiveRegion(Box::new(self.clone()));
        let mut opts = Map::new();
        opts.insert(
            "dependsOn".into(),
            Value::Array(self.depends_on.into_iter().map(Value::String).collect()),
        );
        opts.insert("initialDeps".into(), Value::Object(initial_deps_wire));
        opts.insert("initial".into(), Value::Array(initial));
        Node::with_parts("liveRegion", opts, Some(self.name), Map::new())
            .when(self.included)
            .with_interactive(snapshot)
    }
}

impl IntoNode for LiveRegion {
    fn into_node(self) -> Node {
        self.materialize_with_record(&Map::new())
    }
}
