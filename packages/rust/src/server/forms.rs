//! `POST {page-path}/forms/{tbtopForm}` — validate, run the submit handler, answer with
//! Inertia's redirect + flash (`tbtop.effects`) or, for a JSON client, `{effects}`.

use laravel::http::{IntoResponse, Json, Redirect, Response, StatusCode};
use laravel::inertia::{self, Inertia};
use laravel::routing::Params;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::dsl::{FormBuilder, FormSubmitCtx};
use crate::error::AdminError;

use super::context::ResolvedPage;

/// The Inertia flash key the client reads form effects from (`page.flash["tbtop.effects"]`).
pub const EFFECTS_FLASH_KEY: &str = "tbtop.effects";

#[derive(Deserialize)]
pub(crate) struct FormRoute {
    #[serde(rename = "tbtopForm")]
    form: String,
}

pub(crate) async fn submit(
    Params(route): Params<FormRoute>,
    page: ResolvedPage,
    inertia: Inertia,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, AdminError> {
    let form = page
        .registry
        .form(&route.form)
        .cloned()
        .ok_or_else(|| AdminError::not_found("Form not found."))?;
    let validated = match validated(&page, &form, &body).await {
        Ok(validated) => validated,
        Err(failure) => return failed(&page, &inertia, failure),
    };
    if form.submit_handler.is_none() {
        return Ok(Json(json!({ "effects": [] })).into_response());
    }
    match run_handler(&page, &form, validated).await {
        Ok(effects) => Ok(succeeded(&page, &inertia, effects)),
        Err(err) => failed(&page, &inertia, err),
    }
}

/// `body` checked against the form's rules: only its declared keys.
pub(crate) async fn validated(
    page: &ResolvedPage,
    form: &FormBuilder,
    body: &Map<String, Value>,
) -> Result<Map<String, Value>, AdminError> {
    let locales = page.admin().content_locales();
    let rules = form.field_rule_entries(&locales);
    let validator = page
        .admin()
        .validator()
        .attributes(form.field_attributes(&locales));
    Ok(validator.validate(body, &rules).await?)
}

/// The form's submit handler on validated data: its effects as the wire lists them (none
/// without a handler).
pub(crate) async fn run_handler(
    page: &ResolvedPage,
    form: &FormBuilder,
    data: Map<String, Value>,
) -> Result<Value, AdminError> {
    let Some(ref handler) = form.submit_handler else {
        return Ok(json!([]));
    };
    let effects = handler(FormSubmitCtx {
        data,
        user: page.ctx().user.clone(),
    })
    .await?;
    Ok(effects.to_value())
}

/// Inertia gets a `303` to the first `redirect` effect (else back) with the other effects
/// flashed; a JSON client gets `{effects}`.
fn succeeded(page: &ResolvedPage, inertia: &Inertia, effects: Value) -> Response {
    if !page.req.meta.inertia {
        return Json(json!({ "effects": effects })).into_response();
    }
    let mut target: Option<String> = None;
    let mut flashed: Vec<Value> = Vec::new();
    for effect in effects.as_array().into_iter().flatten() {
        match effect.get("kind").and_then(Value::as_str) {
            Some("redirect") if target.is_none() => {
                target = effect.get("href").and_then(Value::as_str).map(String::from);
            }
            _ => flashed.push(effect.clone()),
        }
    }
    if !flashed.is_empty() {
        inertia.flash(EFFECTS_FLASH_KEY, flashed);
    }
    see_other(target.unwrap_or_else(|| page.req.back()))
}

/// Validation errors go back to the form: Inertia gets a `303` back with the errors in its
/// error bag, a JSON client a `422`. Any other error is its own response.
fn failed(page: &ResolvedPage, inertia: &Inertia, err: AdminError) -> Result<Response, AdminError> {
    let AdminError::Validation(errors) = err else {
        return Err(err);
    };
    if !page.req.meta.inertia {
        return Err(AdminError::Validation(errors));
    }
    let bag: inertia::ValidationErrors = errors
        .into_iter()
        .flat_map(|(field, messages)| messages.into_iter().map(move |m| (field.clone(), m)))
        .collect();
    inertia.with_errors(bag);
    Ok(see_other(page.req.back()))
}

fn see_other(location: String) -> Response {
    Redirect::to(location)
        .into_response()
        .with_status(StatusCode::SEE_OTHER)
}
