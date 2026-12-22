//! Action buttons (`action` nodes) and their server handlers.

use std::future::Future;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::error::AdminError;

use super::callback::{Callback, CallbackData, decode_fields, decode_value, decoding};
use super::cond::Cond;
use super::context::{AuthUser, RenderContext};
use super::effects::Effects;
use super::enums::{ButtonSize, ModalSize, Need};
use super::node::{Embedded, Icon, IconPosition, IntoNode, Node};
use super::walk::Interactive;

/// Payload passed to server-side action handlers and modal queries.
///
/// Each part deserializes into its type parameter: `Form` from the validated form values,
/// `Row` from the clicked row, `Key` from each selected row id. The defaults keep the raw
/// JSON, so `|ctx: ActionCtx|` takes everything untyped; [`RowCtx`] and [`SelectionCtx`]
/// name the common single-part shapes.
///
/// ```
/// use serde::Deserialize;
/// use tbtop_admin::prelude::*;
///
/// #[derive(Deserialize)]
/// struct PostRow {
///     id: i64,
/// }
///
/// let s = S::new();
/// let publish = s.action("publish").on_row(|ctx: RowCtx<PostRow>| async move {
///     let id = ctx.row.map(|row| row.id);
///     Ok(Effects::new().notify(format!("Published {id:?}")))
/// });
/// ```
#[derive(Debug, Clone)]
pub struct ActionCtx<Form = Map<String, Value>, Row = Map<String, Value>, Key = Value> {
    /// Submitted form values (`needs: ["form"]`); a mismatch with `Form` is a `422`.
    pub form: Form,
    /// The clicked row (`needs: ["row"]`); a mismatch with `Row` is a `400`.
    pub row: Option<Row>,
    /// Selected row ids (`needs: ["selection"]`); a mismatch with `Key` is a `400`.
    pub selection: Vec<Key>,
    /// The signed-in user.
    pub user: Option<AuthUser>,
}

impl Default for ActionCtx {
    fn default() -> Self {
        Self {
            form: Map::new(),
            row: None,
            selection: Vec::new(),
            user: None,
        }
    }
}

/// An [`ActionCtx`] with a typed row (`on_row`).
pub type RowCtx<Row = Map<String, Value>> = ActionCtx<Map<String, Value>, Row>;
/// An [`ActionCtx`] with typed selected ids (`on_selection`).
pub type SelectionCtx<Key = Value> = ActionCtx<Map<String, Value>, Map<String, Value>, Key>;

impl ActionCtx {
    /// Deserializes each part into the handler's types.
    fn decode<Form, Row, Key>(self) -> Result<ActionCtx<Form, Row, Key>, AdminError>
    where
        Form: DeserializeOwned,
        Row: DeserializeOwned,
        Key: DeserializeOwned,
    {
        Ok(ActionCtx {
            form: decode_fields(self.form)?,
            row: self
                .row
                .map(|row| decode_value(Value::Object(row)))
                .transpose()?,
            selection: decode_value(Value::Array(self.selection))?,
            user: self.user,
        })
    }
}

/// Server action handler.
pub type ActionHandlerFn = Callback<ActionCtx, Effects>;
/// Modal data query.
pub type ModalQueryFn = Callback<ActionCtx, Value>;

/// What clicking the action does (`structure.schema.json#/$defs/actionSpec`).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum SpecKind {
    Visit {
        href: String,
    },
    Submit {
        #[serde(skip_serializing_if = "Option::is_none")]
        form: Option<String>,
    },
    Server {
        needs: Vec<Need>,
    },
    Modal {
        title: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        description: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        body: Option<Value>,
    },
    Custom {
        handler: String,
        params: Map<String, Value>,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SpecWire {
    #[serde(flatten)]
    kind: SpecKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    validate: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    new_tab: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<ModalSize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    slide_over: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    query: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    query_needs: Option<Vec<Need>>,
}

/// Fluent builder for an `action` node.
#[must_use]
#[derive(Clone)]
pub struct ActionBuilder {
    /// Action name (endpoint key).
    pub name: String,
    opts: Map<String, Value>,
    tail: Map<String, Value>,
    spec: Option<SpecKind>,
    modal_body: Option<Node>,
    modal_size: Option<ModalSize>,
    slide_over: bool,
    new_tab: bool,
    /// Whether the endpoint skips validating the surrounding form.
    pub skip_validation: bool,
    /// Gate ability and its arguments.
    pub ability: Option<(String, Vec<Value>)>,
    /// Whether the action is exposed to MCP tools.
    pub mcp_enabled: bool,
    meta: Map<String, Value>,
    included: bool,
    /// Server handler.
    pub handler: Option<ActionHandlerFn>,
    /// Modal data query.
    pub modal_query: Option<ModalQueryFn>,
    /// Context the modal query needs.
    pub modal_query_needs: Vec<Need>,
    pub(crate) ctx: Option<RenderContext>,
}

impl std::fmt::Debug for ActionBuilder {
    // Handlers are closures; show the wire-facing state.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActionBuilder")
            .field("name", &self.name)
            .field("opts", &self.opts)
            .field("spec", &self.spec)
            .field("ability", &self.ability)
            .field("included", &self.included)
            .finish_non_exhaustive()
    }
}

impl ActionBuilder {
    /// An action named `name` (no authorization context; see [`crate::dsl::S::action`]).
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            opts: Map::new(),
            tail: Map::new(),
            spec: None,
            modal_body: None,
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
            ctx: None,
        }
    }

    /// Button label.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.opts
            .insert("label".into(), Value::String(label.into()));
        self
    }

    /// Button color (a theme token such as [`crate::dsl::Color::Primary`], or any client color).
    pub fn color(mut self, color: impl Into<String>) -> Self {
        self.opts
            .insert("color".into(), Value::String(color.into()));
        self
    }

    /// Badge text with an optional color.
    pub fn badge(mut self, count: impl ToString, color: Option<&str>) -> Self {
        self.opts
            .insert("badge".into(), Value::String(count.to_string()));
        if let Some(c) = color {
            self.opts
                .insert("badgeColor".into(), Value::String(c.into()));
        }
        self
    }

    /// Keyboard shortcut (`mod+s`).
    pub fn keybinding(mut self, keys: impl Into<String>) -> Self {
        self.opts
            .insert("keybinding".into(), Value::String(keys.into()));
        self
    }

    /// Navigates to `href`.
    pub fn url(mut self, href: impl Into<String>) -> Self {
        self.spec = Some(SpecKind::Visit { href: href.into() });
        self
    }

    /// Opens the [`ActionBuilder::url`] in a new tab.
    pub fn open_url_in_new_tab(mut self) -> Self {
        self.new_tab = true;
        self
    }

    /// Submits the surrounding form.
    pub fn submit(mut self) -> Self {
        self.spec = Some(SpecKind::Submit { form: None });
        self
    }

    /// Submits the form named `form`.
    pub fn submit_form(mut self, form: impl Into<String>) -> Self {
        self.spec = Some(SpecKind::Submit {
            form: Some(form.into()),
        });
        self
    }

    /// Server handler receiving the context `needs` asks the client for.
    pub fn handle<Form, Row, Key, Fut>(
        self,
        handler: impl Fn(ActionCtx<Form, Row, Key>) -> Fut + Send + Sync + 'static,
        needs: impl IntoIterator<Item = Need>,
    ) -> Self
    where
        Form: CallbackData,
        Row: CallbackData,
        Key: CallbackData,
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        let handler = decoding(ActionCtx::decode::<Form, Row, Key>, handler);
        self.with_handler(handler, needs)
    }

    fn with_handler(
        mut self,
        handler: ActionHandlerFn,
        needs: impl IntoIterator<Item = Need>,
    ) -> Self {
        self.handler = Some(handler);
        self.spec = Some(SpecKind::Server {
            needs: needs.into_iter().collect(),
        });
        self
    }

    /// Server action with no client context (`needs: []`).
    pub fn on_click<Fut>(self, handler: impl Fn(ActionCtx) -> Fut + Send + Sync + 'static) -> Self
    where
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        self.handle(handler, [])
    }

    /// Server action for a table row (`needs: ["row"]`).
    pub fn on_row<Row, Fut>(
        self,
        handler: impl Fn(RowCtx<Row>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Row: CallbackData,
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        self.handle(handler, [Need::Row])
    }

    /// Server action for selected table rows (`needs: ["selection"]`).
    pub fn on_selection<Key, Fut>(
        self,
        handler: impl Fn(SelectionCtx<Key>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Key: CallbackData,
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        self.handle(handler, [Need::Selection])
    }

    /// Server action receiving the active form values (`needs: ["form"]`).
    pub fn on_form<Form, Fut>(
        self,
        handler: impl Fn(ActionCtx<Form>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Form: CallbackData,
        Fut: Future<Output = Result<Effects, AdminError>> + Send + 'static,
    {
        self.handle(handler, [Need::Form])
    }

    /// Skips validating the surrounding form before the handler runs.
    pub fn without_validation(mut self) -> Self {
        self.skip_validation = true;
        self
    }

    /// Asks for confirmation first.
    pub fn confirm(mut self, title: impl Into<String>, description: Option<&str>) -> Self {
        let mut c = Map::new();
        c.insert("title".into(), Value::String(title.into()));
        if let Some(d) = description {
            c.insert("description".into(), Value::String(d.into()));
        }
        self.opts.insert("confirm".into(), Value::Object(c));
        self
    }

    /// Opens a modal with an optional body (often a form).
    pub fn modal(
        mut self,
        title: impl Into<String>,
        body: Option<Node>,
        description: Option<&str>,
    ) -> Self {
        self.spec = Some(SpecKind::Modal {
            title: title.into(),
            description: description.map(String::from),
            body: None,
        });
        self.modal_body = body;
        self
    }

    /// Modal width.
    pub fn modal_width(mut self, width: ModalSize) -> Self {
        self.modal_size = Some(width);
        self
    }

    /// Renders the modal as a slide-over panel.
    pub fn slide_over(mut self) -> Self {
        self.slide_over = true;
        self
    }

    /// Modal data query, run with the context `needs` asks the client for.
    pub fn query<Form, Row, Key, Fut>(
        mut self,
        f: impl Fn(ActionCtx<Form, Row, Key>) -> Fut + Send + Sync + 'static,
        needs: impl IntoIterator<Item = Need>,
    ) -> Self
    where
        Form: CallbackData,
        Row: CallbackData,
        Key: CallbackData,
        Fut: Future<Output = Result<Value, AdminError>> + Send + 'static,
    {
        let query = decoding(ActionCtx::decode::<Form, Row, Key>, f);
        self.modal_query = Some(query);
        self.modal_query_needs = needs.into_iter().collect();
        self
    }

    /// Button size.
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.opts.insert("size".into(), size.as_str().into());
        self
    }

    /// Outlined button style.
    pub fn outlined(mut self) -> Self {
        self.opts.insert("outlined".into(), Value::Bool(true));
        self
    }

    /// Renders as a link.
    pub fn link(mut self) -> Self {
        self.opts.insert("as".into(), Value::String("link".into()));
        self
    }

    /// Renders as a button.
    pub fn button(mut self) -> Self {
        self.opts
            .insert("as".into(), Value::String("button".into()));
        self
    }

    /// Runs a client handler registered with `registerActionHandler`.
    pub fn custom(mut self, handler: impl Into<String>, params: Map<String, Value>) -> Self {
        self.spec = Some(SpecKind::Custom {
            handler: handler.into(),
            params,
        });
        self
    }

    /// Icon before the label.
    pub fn icon(self, name: impl Into<String>) -> Self {
        self.icon_pos(name, IconPosition::Left)
    }

    /// Icon at the given position.
    pub fn icon_pos(mut self, name: impl Into<String>, position: IconPosition) -> Self {
        self.tail
            .insert("icon".into(), Icon::new(name, position).to_value());
        self
    }

    /// Tooltip.
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.tail
            .insert("tooltip".into(), Value::String(text.into()));
        self
    }

    /// Requires the gate `ability`: hidden when denied, and the endpoint answers 403.
    pub fn authorize(mut self, ability: impl Into<String>) -> Self {
        self.ability = Some((ability.into(), Vec::new()));
        self
    }

    /// Exposes (or hides) the action to MCP tools.
    pub fn mcp(mut self, enabled: bool) -> Self {
        self.mcp_enabled = enabled;
        self
    }

    /// Hides the button while `cond` holds.
    pub fn hidden_if(mut self, cond: Cond) -> Self {
        self.meta.insert("hiddenIf".into(), cond.into_value());
        self
    }

    /// Disables the button while `cond` holds.
    pub fn disabled_if(mut self, cond: Cond) -> Self {
        self.meta.insert("disabledIf".into(), cond.into_value());
        self
    }

    /// Conditional existence: when `false`, the parent drops this action.
    pub fn when(mut self, cond: bool) -> Self {
        self.included = cond;
        self
    }

    /// Sets the authorization context when the action has none (tables pass theirs down).
    pub(crate) fn inherit_ctx(mut self, ctx: Option<&RenderContext>) -> Self {
        if self.ctx.is_none() {
            self.ctx = ctx.cloned();
        }
        self
    }

    /// No handler and no modal query: nothing on the server answers its name (a
    /// `url()` link, a `submit()`, a custom client handler such as `export_action`),
    /// so the name may repeat on a page.
    pub(crate) const fn is_client_only(&self) -> bool {
        self.handler.is_none() && self.modal_query.is_none()
    }

    /// What the server handler reads: the form, a row, a selection.
    #[must_use]
    pub fn needs(&self) -> &[Need] {
        match &self.spec {
            Some(SpecKind::Server { needs }) => needs,
            _ => &[],
        }
    }

    /// A client handler (`custom()`): it runs in the browser.
    #[must_use]
    pub fn is_custom(&self) -> bool {
        matches!(self.spec, Some(SpecKind::Custom { .. }))
    }

    /// The action's button label.
    #[must_use]
    pub fn label_text(&self) -> Option<&str> {
        self.opts.get("label").and_then(Value::as_str)
    }

    fn is_denied(&self) -> bool {
        match (&self.ability, &self.ctx) {
            (Some((ability, args)), Some(ctx)) => !ctx.allows(ability, args),
            _ => false,
        }
    }
}

impl IntoNode for ActionBuilder {
    fn into_node(mut self) -> Node {
        let mut embedded = Embedded::default();
        let body = self.modal_body.take().and_then(|b| embedded.one(b));
        let denied = self.is_denied();
        let included = self.included;
        let snapshot = Interactive::Action(Box::new(self.clone()));

        let mut opts = self.opts;
        opts.extend(self.tail);
        if let Some(mut kind) = self.spec {
            if let SpecKind::Modal { body: slot, .. } = &mut kind {
                *slot = body;
            }
            let is_visit = matches!(kind, SpecKind::Visit { .. });
            let has_query = self.modal_query.is_some();
            let spec = SpecWire {
                kind,
                validate: self.skip_validation.then_some(false),
                new_tab: (self.new_tab && is_visit).then_some(true),
                size: self.modal_size,
                slide_over: self.slide_over.then_some(true),
                query: has_query.then_some(true),
                query_needs: has_query.then_some(self.modal_query_needs),
            };
            opts.insert(
                "spec".into(),
                serde_json::to_value(spec).expect("action spec serialization is infallible"),
            );
        }
        let node = Node::with_parts("action", opts, Some(self.name), self.meta)
            .with_interactive(snapshot)
            .with_embedded(embedded);
        match (included, denied) {
            (false, _) => node.when(false),
            (true, true) => node.denied(),
            (true, false) => node,
        }
    }
}

/// Prebuilt export action (client handler `tbtop.export`) for table headers: CSV and XLSX.
pub fn export_action(filename: impl Into<String>) -> ActionBuilder {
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
