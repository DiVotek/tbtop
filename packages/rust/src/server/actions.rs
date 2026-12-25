//! `POST {page-path}/actions/{tbtopAction}` (`{effects}`) and
//! `POST {page-path}/actions/{tbtopAction}/data` (the modal's `query()`, `{data}`).

use laravel::http::{IntoResponse, Json, Response};
use laravel::routing::Params;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::dsl::{ActionBuilder, ActionCtx};
use crate::error::AdminError;

use super::context::ResolvedPage;
use super::tables::bulk::{self, Bulk};

#[derive(Deserialize)]
pub(crate) struct ActionRoute {
    #[serde(rename = "tbtopAction")]
    action: String,
}

/// What the client posts for an action, either bare or wrapped in `{payload}`.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActionPayload {
    #[serde(default)]
    pub form: Map<String, Value>,
    #[serde(default)]
    pub row: Option<Map<String, Value>>,
    #[serde(default)]
    pub selection: Vec<Value>,
    #[serde(default)]
    pub bulk: Option<Bulk>,
    #[serde(default)]
    pub form_name: Option<String>,
}

impl ActionPayload {
    /// Reads `{payload: {...}, formName?}` or the bare payload; a mistyped one is a `400`.
    fn from_body(mut body: Map<String, Value>) -> Result<Self, AdminError> {
        let outer_form_name = body
            .get("formName")
            .and_then(Value::as_str)
            .map(String::from);
        let inner = match body.remove("payload") {
            Some(Value::Object(payload)) => payload,
            _ => body,
        };
        let mut payload: Self = serde_json::from_value(Value::Object(inner))?;
        if payload.form_name.is_none() {
            payload.form_name = outer_form_name;
        }
        Ok(payload)
    }
}

fn find_action(page: &ResolvedPage, name: &str) -> Result<ActionBuilder, AdminError> {
    page.registry
        .action(name)
        .cloned()
        .ok_or_else(|| AdminError::not_found("Action not found."))
}

pub(crate) async fn run(
    Params(route): Params<ActionRoute>,
    page: ResolvedPage,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let payload = ActionPayload::from_body(body)?;
    let effects = run_payload(&page, &route.action, payload).await?;
    Ok(Json(json!({ "effects": effects })).into_response())
}

/// Runs the action `name` of `page` on `payload` behind its gate: the effects as the wire
/// lists them. Shared by the endpoint and the MCP `execute` tool.
pub(crate) async fn run_payload(
    page: &ResolvedPage,
    name: &str,
    payload: ActionPayload,
) -> Result<Value, AdminError> {
    let action = find_action(page, name)?;
    if let Some((ref ability, ref args)) = action.ability
        && !page.ctx().allows(ability, args)
    {
        return Err(AdminError::forbidden("Forbidden."));
    }
    let form = narrow_form(page, &action, &payload).await?;
    let Some(handler) = action.handler else {
        return Ok(json!([]));
    };
    let selection =
        bulk::selection(page, &action.name, payload.bulk.as_ref(), payload.selection).await?;
    let effects = handler(ActionCtx {
        form,
        row: payload.row,
        selection,
        user: page.ctx().user.clone(),
    })
    .await?;
    Ok(effects.to_value())
}

/// The form payload narrowed to the named form's declared keys: validated, or as-is
/// (normalized) for an action marked `without_validation()`.
async fn narrow_form(
    page: &ResolvedPage,
    action: &ActionBuilder,
    payload: &ActionPayload,
) -> Result<Map<String, Value>, AdminError> {
    let Some(form) = payload
        .form_name
        .as_deref()
        .and_then(|name| page.registry.form(name))
    else {
        return Ok(payload.form.clone());
    };
    let locales = page.admin().content_locales();
    let rules = form.field_rule_entries(&locales);
    let validator = page
        .admin()
        .validator()
        .attributes(form.field_attributes(&locales));
    if action.skip_validation {
        return Ok(validator.declared_only(&payload.form, &rules));
    }
    Ok(validator.validate(&payload.form, &rules).await?)
}

pub(crate) async fn data(
    Params(route): Params<ActionRoute>,
    page: ResolvedPage,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let action = page
        .registry
        .action(&route.action)
        .cloned()
        .ok_or_else(|| AdminError::not_found("Modal action not found."))?;
    let Some(query) = action.modal_query else {
        return Ok(Json(json!({ "data": {} })).into_response());
    };
    let payload = ActionPayload::from_body(body)?;
    let data = query(ActionCtx {
        form: payload.form,
        row: payload.row,
        selection: payload.selection,
        user: page.ctx().user.clone(),
    })
    .await?;
    // The modal's stored uploads ship with their URLs, as a page form's do.
    let data = match (
        data,
        super::upload_urls::modal_form(&page.structure, &route.action),
    ) {
        (Value::Object(record), Some(form)) => {
            Value::Object(super::upload_urls::with_upload_urls(&page, form, record)?)
        }
        (other, _) => other,
    };
    Ok(Json(json!({ "data": data })).into_response())
}
