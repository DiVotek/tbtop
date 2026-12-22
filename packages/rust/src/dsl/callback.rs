//! The one shape every endpoint callback in the DSL takes, and the typed decoding of the
//! data a callback receives.

use std::future::Future;
use std::sync::Arc;

use futures::future::{BoxFuture, ready};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use serde_path_to_error::Segment;

use crate::error::AdminError;
use crate::validation::ValidationErrors;

/// An endpoint callback: async, fallible, shareable across requests.
///
/// Builders take a closure returning a future (`|ctx| async move { ...; Ok(..) }`) and
/// store it as this type; synchronous code is written the same way.
pub type Callback<A, R> = Arc<dyn Fn(A) -> BoxFuture<'static, Result<R, AdminError>> + Send + Sync>;

/// What a typed callback argument needs: it deserializes from the request's JSON and moves
/// into the callback's future. Implemented for every such type.
pub trait CallbackData: DeserializeOwned + Send + 'static {}
impl<T: DeserializeOwned + Send + 'static> CallbackData for T {}

/// Wraps an async closure into a [`Callback`].
pub(crate) fn from_async<A, R, F, Fut>(f: F) -> Callback<A, R>
where
    F: Fn(A) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<R, AdminError>> + Send + 'static,
{
    Arc::new(move |arg| Box::pin(f(arg)))
}

/// Wraps an async closure over `B` into a [`Callback`] over `A`: `decode` turns the raw
/// argument into the closure's, and its error answers without calling the closure.
pub(crate) fn decoding<A, B, R, F, Fut>(
    decode: fn(A) -> Result<B, AdminError>,
    f: F,
) -> Callback<A, R>
where
    A: 'static,
    B: 'static,
    R: Send + 'static,
    F: Fn(B) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<R, AdminError>> + Send + 'static,
{
    Arc::new(move |arg| match decode(arg) {
        Ok(typed) => Box::pin(f(typed)),
        Err(err) => Box::pin(ready(Err(err))),
    })
}

/// Deserializes validated field data into `T`. A value that does not fit `T` is a `422`
/// on the field that holds it (dot path, as validation keys are); a mismatch that names no
/// field is a `400`.
pub(crate) fn decode_fields<T: DeserializeOwned>(
    data: Map<String, Value>,
) -> Result<T, AdminError> {
    serde_path_to_error::deserialize(Value::Object(data)).map_err(|err| {
        let path = field_path(err.path());
        let inner = err.into_inner();
        match path.or_else(|| missing_field(&inner)) {
            Some(field) => field_error(field, &inner),
            None => AdminError::from(inner),
        }
    })
}

/// Deserializes client data that is not a validated form (a row, a selection): any
/// mismatch is a `400`.
pub(crate) fn decode_value<T: DeserializeOwned>(value: Value) -> Result<T, AdminError> {
    Ok(serde_json::from_value(value)?)
}

/// A `422` for `field`.
pub(crate) fn field_error(field: String, err: &serde_json::Error) -> AdminError {
    let message = format!("The {} field is invalid: {err}.", field.replace('_', " "));
    AdminError::Validation(ValidationErrors::from([(field, vec![message])]))
}

/// The dotted path (`items.0.sku`) of the value a deserialize error points at, if any.
fn field_path(path: &serde_path_to_error::Path) -> Option<String> {
    let parts: Vec<String> = path
        .iter()
        .filter_map(|segment| match segment {
            Segment::Map { key } => Some(key.clone()),
            Segment::Seq { index } => Some(index.to_string()),
            Segment::Enum { .. } | Segment::Unknown => None,
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("."))
}

/// The field a top-level "missing field `name`" error names (serde's fixed wording).
fn missing_field(err: &serde_json::Error) -> Option<String> {
    let text = err.to_string();
    let rest = text.strip_prefix("missing field `")?;
    rest.split_once('`').map(|(name, _)| name.to_string())
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;
    use serde_json::json;

    use super::*;

    #[derive(Debug, Deserialize)]
    #[allow(dead_code)]
    struct Post {
        title: String,
        views: u32,
        tags: Vec<String>,
    }

    fn map(value: Value) -> Map<String, Value> {
        serde_json::from_value(value).unwrap()
    }

    fn errors(err: AdminError) -> ValidationErrors {
        match err {
            AdminError::Validation(errors) => errors,
            other => panic!("expected a 422, got {other:?}"),
        }
    }

    #[test]
    fn mismatches_name_the_field() {
        let wrong = decode_fields::<Post>(map(json!({ "title": "A", "views": "x", "tags": [] })));
        assert_eq!(
            errors(wrong.unwrap_err()).keys().collect::<Vec<_>>(),
            ["views"]
        );
        let nested = decode_fields::<Post>(map(json!({ "title": "A", "views": 1, "tags": [1] })));
        assert_eq!(
            errors(nested.unwrap_err()).keys().collect::<Vec<_>>(),
            ["tags.0"]
        );
        let missing = decode_fields::<Post>(map(json!({ "views": 1, "tags": [] })));
        assert_eq!(
            errors(missing.unwrap_err()).keys().collect::<Vec<_>>(),
            ["title"]
        );
    }

    #[test]
    fn a_shape_mismatch_without_a_field_is_a_bad_request() {
        let err = decode_fields::<Vec<String>>(Map::new()).unwrap_err();
        assert_eq!(err.status_code(), 400);
        assert_eq!(
            decode_value::<Vec<u32>>(json!(["x"]))
                .unwrap_err()
                .status_code(),
            400
        );
    }
}
