use std::future::Future;
use std::sync::Arc;

use futures::future::BoxFuture;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::error::AdminError;

use super::cond::Cond;
use super::context::{AuthUser, RenderContext};
use super::effects::Effects;
use super::node::{IntoNode, Node, icon_value};
use super::s::Registry;

const MODAL_SIZES: &[&str] = &[
    "sm", "md", "lg", "xl", "2xl", "3xl", "4xl", "5xl", "6xl", "7xl", "full",
];
const BUTTON_SIZES: &[&str] = &["sm", "md", "lg"];

/// Payload passed to server-side action handlers and modal queries.
#[derive(Debug, Clone, Default)]
pub struct ActionCtx {
    pub form: Map<String, Value>,
    pub row: Option<Map<String, Value>>,
    pub selection: Vec<Value>,
    pub user: Option<AuthUser>,
}

impl ActionCtx {
    /// Deserializes the active table row into a typed `serde` struct.
    pub fn row_as<T: DeserializeOwned>(&self) -> Result<T, AdminError> {
        let row = self
            .row
            .as_ref()
            .ok_or_else(|| AdminError::bad_request("Missing row context."))?;
        Ok(serde_json::from_value(Value::Object(row.clone()))?)
    }

    /// Deserializes the submitted form map into a typed `serde` struct.
    pub fn form_as<T: DeserializeOwned>(&self) -> Result<T, AdminError> {
        Ok(serde_json::from_value(Value::Object(self.form.clone()))?)
    }

    /// Deserializes the selected row IDs into a typed `Vec<T>`.
    pub fn selection_as<T: DeserializeOwned>(&self) -> Result<Vec<T>, AdminError> {
        Ok(serde_json::from_value(Value::Array(
            self.selection.clone(),
        ))?)
    }
}

pub type ActionHandlerFn =
    Arc<dyn Fn(ActionCtx) -> BoxFuture<'static, Result<Effects, AdminError>> + Send + Sync>;

pub type ModalQueryFn =
    Arc<dyn Fn(ActionCtx) -> BoxFuture<'static, Result<Value, AdminError>> + Send + Sync>;

/// Fluent builder for an `action` node.
#[derive(Clone)]
pub struct ActionBuilder {
    pub name: String,
    opts: Map<String, Value>,
    tail: Map<String, Value>,
    spec: Option<Map<String, Value>>,
    modal_size: Option<String>,
    slide_over: bool,
    new_tab: bool,
    pub skip_validation: bool,
    pub ability: Option<(String, Vec<Value>)>,
    pub mcp_enabled: bool,
    meta: Map<String, Value>,
    included: bool,
    pub handler: Option<ActionHandlerFn>,
    pub modal_query: Option<ModalQueryFn>,
    pub modal_query_needs: Vec<String>,
    pub(crate) registry: Option<Registry>,
    pub(crate) ctx: Option<RenderContext>,
}

impl std::fmt::Debug for ActionBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActionBuilder")
            .field("name", &self.name)
            .field("spec", &self.spec)
            .finish()
    }
}

impl ActionBuilder {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            opts: Map::new(),
            tail: Map::new(),
            spec: None,
            modal_size: None,
            slide_over: false,
            new_tab: false,
            skip_validation: false,
            ability: None,
            mcp_enabled: true,
            meta: Map::new(),
            included: true,
            handler: None,
            modal_query: None,
            modal_query_needs: Vec::new(),
            registry: None,
            ctx: None,
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.opts
            .insert("label".into(), Value::String(label.into()));
        self
    }

    pub fn color(mut self, color: impl Into<String>) -> Self {
        self.opts
            .insert("color".into(), Value::String(color.into()));
        self
    }

    pub fn badge(mut self, count: impl ToString, color: Option<&str>) -> Self {
        self.opts
            .insert("badge".into(), Value::String(count.to_string()));
        if let Some(c) = color {
            self.opts
                .insert("badgeColor".into(), Value::String(c.into()));
        }
        self
    }

    pub fn keybinding(mut self, keys: impl Into<String>) -> Self {
        self.opts
            .insert("keybinding".into(), Value::String(keys.into()));
        self
    }

    pub fn url(mut self, href: impl Into<String>) -> Self {
        let mut s = Map::new();
        s.insert("type".into(), Value::String("visit".into()));
        s.insert("href".into(), Value::String(href.into()));
        self.spec = Some(s);
        self
    }

    pub fn open_url_in_new_tab(mut self) -> Self {
        self.new_tab = true;
        self
    }

    pub fn submit(mut self) -> Self {
        let mut s = Map::new();
        s.insert("type".into(), Value::String("submit".into()));
        self.spec = Some(s);
        self
    }

    pub fn submit_form(mut self, form: impl Into<String>) -> Self {
        let mut s = Map::new();
        s.insert("type".into(), Value::String("submit".into()));
        s.insert("form".into(), Value::String(form.into()));
        self.spec = Some(s);
        self
    }

    /// Synchronous handler convenience wrapper.
    pub fn handle(
        self,
        handler: impl Fn(ActionCtx) -> Effects + Send + Sync + 'static,
        needs: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        let f = Arc::new(handler);
        self.handle_async(
            move |ctx| {
                let f = Arc::clone(&f);
                async move { Ok(f(ctx)) }
            },
            needs,
        )
    }

    /// Async server-side handler (no `Box::pin` required).
    pub fn handle_async<Fut>(
        mut self,
        handler: impl Fn(ActionCtx) -> Fut + Send + Sync + 'static,
        needs: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self
    where
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        let h = Arc::new(handler);
        self.handler = Some(Arc::new(move |ctx| {
            let h = Arc::clone(&h);
            Box::pin(async move { h(ctx).await })
        }));
        let mut s = Map::new();
        s.insert("type".into(), Value::String("server".into()));
        s.insert(
            "needs".into(),
            Value::Array(needs.into_iter().map(|n| Value::String(n.into())).collect()),
        );
        self.spec = Some(s);
        self
    }

    /// Server action with no client context dependencies (`needs: []`).
    pub fn on_click(self, handler: impl Fn(ActionCtx) -> Effects + Send + Sync + 'static) -> Self {
        self.handle(handler, Vec::<&str>::new())
    }

    /// Async server action with no client context dependencies (`needs: []`).
    pub fn on_click_async<Fut>(
        self,
        handler: impl Fn(ActionCtx) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        self.handle_async(handler, Vec::<&str>::new())
    }

    /// Server action for a table row (`needs: ["row"]`).
    pub fn on_row(self, handler: impl Fn(ActionCtx) -> Effects + Send + Sync + 'static) -> Self {
        self.handle(handler, ["row"])
    }

    /// Async server action for a table row (`needs: ["row"]`).
    pub fn on_row_async<Fut>(
        self,
        handler: impl Fn(ActionCtx) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        self.handle_async(handler, ["row"])
    }

    /// Server action for selected table rows (`needs: ["selection"]`).
    pub fn on_selection(
        self,
        handler: impl Fn(ActionCtx) -> Effects + Send + Sync + 'static,
    ) -> Self {
        self.handle(handler, ["selection"])
    }

    /// Async server action for selected table rows (`needs: ["selection"]`).
    pub fn on_selection_async<Fut>(
        self,
        handler: impl Fn(ActionCtx) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        self.handle_async(handler, ["selection"])
    }

    /// Server action receiving the active form values (`needs: ["form"]`).
    pub fn on_form(self, handler: impl Fn(ActionCtx) -> Effects + Send + Sync + 'static) -> Self {
        self.handle(handler, ["form"])
    }

    /// Async server action receiving the active form values (`needs: ["form"]`).
    pub fn on_form_async<Fut>(
        self,
        handler: impl Fn(ActionCtx) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        self.handle_async(handler, ["form"])
    }

    pub fn without_validation(mut self) -> Self {
        self.skip_validation = true;
        self
    }

    pub fn confirm(mut self, title: impl Into<String>, description: Option<&str>) -> Self {
        let mut c = Map::new();
        c.insert("title".into(), Value::String(title.into()));
        if let Some(d) = description {
            c.insert("description".into(), Value::String(d.into()));
        }
        self.opts.insert("confirm".into(), Value::Object(c));
        self
    }

    pub fn modal(
        mut self,
        title: impl Into<String>,
        body: Option<Node>,
        description: Option<&str>,
    ) -> Self {
        let mut s = Map::new();
        s.insert("type".into(), Value::String("modal".into()));
        s.insert("title".into(), Value::String(title.into()));
        if let Some(d) = description {
            s.insert("description".into(), Value::String(d.into()));
        }
        if let Some(b) = body
            && b.is_included()
        {
            s.insert("body".into(), b.to_value());
        }
        self.spec = Some(s);
        self
    }

    pub fn modal_width(mut self, width: impl Into<String>) -> Self {
        let width = width.into();
        assert!(
            MODAL_SIZES.contains(&width.as_str()),
            "Invalid modal width \"{width}\". Allowed: {}.",
            MODAL_SIZES.join(", ")
        );
        self.modal_size = Some(width);
        self
    }

    pub fn slide_over(mut self) -> Self {
        self.slide_over = true;
        self
    }

    pub fn query(
        mut self,
        f: impl Fn(ActionCtx) -> Value + Send + Sync + 'static,
        needs: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        let f = Arc::new(f);
        self.modal_query = Some(Arc::new(move |ctx| {
            let f = Arc::clone(&f);
            Box::pin(async move { Ok(f(ctx)) })
        }));
        self.modal_query_needs = needs.into_iter().map(Into::into).collect();
        self
    }

    pub fn size(mut self, size: impl Into<String>) -> Self {
        let size = size.into();
        assert!(
            BUTTON_SIZES.contains(&size.as_str()),
            "Invalid button size \"{size}\". Allowed: {}.",
            BUTTON_SIZES.join(", ")
        );
        self.opts.insert("size".into(), Value::String(size));
        self
    }

    pub fn outlined(mut self) -> Self {
        self.opts.insert("outlined".into(), Value::Bool(true));
        self
    }

    pub fn link(mut self) -> Self {
        self.opts.insert("as".into(), Value::String("link".into()));
        self
    }

    pub fn button(mut self) -> Self {
        self.opts
            .insert("as".into(), Value::String("button".into()));
        self
    }

    pub fn custom(mut self, handler: impl Into<String>, params: Map<String, Value>) -> Self {
        let mut s = Map::new();
        s.insert("type".into(), Value::String("custom".into()));
        s.insert("handler".into(), Value::String(handler.into()));
        s.insert("params".into(), Value::Object(params));
        self.spec = Some(s);
        self
    }

    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.tail.insert("icon".into(), icon_value(name, "left"));
        self
    }

    pub fn icon_pos(mut self, name: impl Into<String>, pos: &str) -> Self {
        self.tail.insert("icon".into(), icon_value(name, pos));
        self
    }

    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.tail
            .insert("tooltip".into(), Value::String(text.into()));
        self
    }

    pub fn authorize(mut self, ability: impl Into<String>) -> Self {
        self.ability = Some((ability.into(), Vec::new()));
        self
    }

    pub fn mcp(mut self, enabled: bool) -> Self {
        self.mcp_enabled = enabled;
        self
    }

    pub fn hidden_if(mut self, cond: Cond) -> Self {
        self.meta.insert("hiddenIf".into(), cond.to_value());
        self
    }

    pub fn disabled_if(mut self, cond: Cond) -> Self {
        self.meta.insert("disabledIf".into(), cond.to_value());
        self
    }

    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }
}

impl IntoNode for ActionBuilder {
    fn into_node(mut self) -> Node {
        if let (Some((ability, args)), Some(ctx)) = (&self.ability, &self.ctx)
            && !ctx.allows(ability, args)
        {
            self.included = false;
        }
        if self.included
            && let Some(ref reg) = self.registry
        {
            reg.actions
                .write()
                .expect("actions lock")
                .insert(self.name.clone(), self.clone());
        }
        let mut opts = self.opts;
        for (k, v) in self.tail {
            opts.insert(k, v);
        }
        if let Some(mut spec) = self.spec.take() {
            if self.skip_validation {
                spec.insert("validate".into(), Value::Bool(false));
            }
            if self.new_tab && spec.get("type").and_then(Value::as_str) == Some("visit") {
                spec.insert("newTab".into(), Value::Bool(true));
            }
            if let Some(size) = self.modal_size.take() {
                spec.insert("size".into(), Value::String(size));
            }
            if self.slide_over {
                spec.insert("slideOver".into(), Value::Bool(true));
            }
            if self.modal_query.is_some() {
                spec.insert("query".into(), Value::Bool(true));
                spec.insert(
                    "queryNeeds".into(),
                    Value::Array(
                        self.modal_query_needs
                            .into_iter()
                            .map(Value::String)
                            .collect(),
                    ),
                );
            }
            opts.insert("spec".into(), Value::Object(spec));
        }
        Node::with_parts("action", opts, Some(self.name), self.meta).when(self.included)
    }
}

/// Prebuilt export action (`tbtop.export`) for table headers.
pub struct ExportAction;

impl ExportAction {
    pub fn make(filename: impl Into<String>) -> ActionBuilder {
        let mut params = Map::new();
        params.insert(
            "formats".into(),
            Value::Array(vec![
                Value::String("csv".into()),
                Value::String("xlsx".into()),
            ]),
        );
        params.insert("maxRows".into(), Value::Number(50000.into()));
        params.insert("filename".into(), Value::String(filename.into()));
        ActionBuilder::new("export")
            .label("Export")
            .custom("tbtop.export", params)
    }
}
