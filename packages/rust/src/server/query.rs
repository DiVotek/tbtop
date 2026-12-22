//! [`QueryParams`]: a strict query-string extractor.
//!
//! The framework's `Query<T>` (`#[laravel::query]`) is lenient by design: an invalid value of
//! an optional parameter silently falls back to its default. The panel's GET endpoints answer
//! `400` instead, so a client bug never reads as "the filter did nothing". Keys use PHP's
//! bracket syntax (`filters[status]=a`, `filters[tags][0]=a`, `columns[]=a`), empty values
//! count as absent (as with `ConvertEmptyStringsToNull`), and numbers arrive as text.

use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::request::Parts;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::error::AdminError;

use super::context::Rejection;

/// The request's query string, deserialized into `T`; a malformed value answers `400`.
pub(crate) struct QueryParams<T>(pub T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequestParts<S> for QueryParams<T> {
    type Rejection = Rejection;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Rejection> {
        let tree = parse(parts.uri.query().unwrap_or(""));
        serde_json::from_value(tree)
            .map(Self)
            .map_err(|err| AdminError::bad_request(format!("Invalid query string: {err}")).into())
    }
}

/// The query string's `key=value` pairs, in order, as sent (for host closures that read
/// arbitrary parameters, such as a chart's `query()`).
pub(crate) struct RawQuery(pub Map<String, Value>);

impl<S: Send + Sync> FromRequestParts<S> for RawQuery {
    type Rejection = Rejection;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Rejection> {
        let pairs = url::form_urlencoded::parse(parts.uri.query().unwrap_or("").as_bytes())
            .map(|(k, v)| (k.into_owned(), Value::String(v.into_owned())))
            .collect();
        Ok(Self(pairs))
    }
}

/// Parses a query string into a JSON tree: `a[b]=1` nests, `a[]=1` and `a[0]=1` make lists.
pub(crate) fn parse(query: &str) -> Value {
    let mut root = Map::new();
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        if value.trim().is_empty() {
            continue;
        }
        let path = key_path(&key);
        insert(&mut root, &path, value.into_owned());
    }
    lists_from_indexes(Value::Object(root))
}

/// `filters[a][]` → `["filters", "a", ""]`.
fn key_path(key: &str) -> Vec<String> {
    let Some(open) = key.find('[') else {
        return vec![key.to_string()];
    };
    let mut path = vec![key[..open].to_string()];
    let mut rest = &key[open..];
    while let Some(inner) = rest.strip_prefix('[') {
        let Some(close) = inner.find(']') else {
            break;
        };
        path.push(inner[..close].to_string());
        rest = &inner[close + 1..];
    }
    path
}

fn insert(node: &mut Map<String, Value>, path: &[String], value: String) {
    let [head, rest @ ..] = path else {
        return;
    };
    if rest.is_empty() {
        node.insert(head.clone(), Value::String(value));
        return;
    }
    let child = node
        .entry(head.clone())
        .or_insert_with(|| Value::Object(Map::new()));
    if !child.is_object() {
        *child = Value::Object(Map::new());
    }
    let Value::Object(child) = child else {
        return;
    };
    if rest == [String::new()] {
        let next = child.len().to_string();
        child.insert(next, Value::String(value));
        return;
    }
    insert(child, rest, value);
}

/// Objects whose keys are all indexes (`0`, `1`, …) become lists, in index order.
fn lists_from_indexes(value: Value) -> Value {
    let Value::Object(map) = value else {
        return value;
    };
    let indexed: Option<Vec<(usize, Value)>> = map
        .iter()
        .map(|(k, v)| k.parse::<usize>().ok().map(|i| (i, v.clone())))
        .collect();
    match indexed {
        Some(mut items) if !items.is_empty() => {
            items.sort_by_key(|(i, _)| *i);
            Value::Array(
                items
                    .into_iter()
                    .map(|(_, v)| lists_from_indexes(v))
                    .collect(),
            )
        }
        _ => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, lists_from_indexes(v)))
                .collect(),
        ),
    }
}

/// `deserialize_with` helpers for numbers sent as text.
pub(crate) mod text {
    use std::str::FromStr;

    use serde::{Deserialize, Deserializer, de};

    /// An optional number given as text (`?page=2`).
    pub fn opt_number<'de, D, T>(de: D) -> Result<Option<T>, D::Error>
    where
        D: Deserializer<'de>,
        T: FromStr,
        T::Err: std::fmt::Display,
    {
        let Some(raw) = Option::<String>::deserialize(de)? else {
            return Ok(None);
        };
        raw.trim()
            .parse()
            .map(Some)
            .map_err(|err| de::Error::custom(format!("`{raw}` is not a valid number: {err}")))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::parse;

    #[test]
    fn nests_brackets_and_lists_indexes() {
        let tree = parse(
            "page=2&filters[status]=draft&filters[tags][1]=b&filters[tags][0]=a\
             &filters[at][from]=2026-01-01&columns[]=x&columns[]=y&search=",
        );
        assert_eq!(
            tree,
            json!({
                "page": "2",
                "filters": {
                    "status": "draft",
                    "tags": ["a", "b"],
                    "at": { "from": "2026-01-01" },
                },
                "columns": ["x", "y"],
            })
        );
    }
}
