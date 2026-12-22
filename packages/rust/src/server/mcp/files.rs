//! `{url}` uploads over MCP: an upload field takes `{"url": "https://…"}`, which the
//! server's [`FetchRemote`](super::FetchRemote) downloads and the field stores as its upload
//! endpoint would; the handler gets the stored path.

use serde_json::{Map, Value};
use url::Url;

use crate::dsl::{FieldBuilder, FormBuilder};
use crate::server::media::mime;
use crate::server::media::url_import::{ImportError, file_name};
use crate::server::uploads::{Upload, store_bytes, upload_config};

use super::surface::Surface;
use super::{RemoteError, ToolResult, agent_err};

/// The downloads one `execute()` may trigger, counted before the first starts.
const MAX_REMOTE_PER_CALL: usize = 20;

/// A `{url: "https://…"}` reference: a string `url`, an optional string `name`, nothing else.
pub(crate) fn is_remote(value: &Value) -> bool {
    let Value::Object(reference) = value else {
        return false;
    };
    reference.get("url").is_some_and(Value::is_string)
        && reference
            .iter()
            .all(|(key, part)| part.is_string() && (key == "url" || key == "name"))
}

/// The value at a dotted `path` (list indexes as numbers).
pub(crate) fn data_get<'v>(value: &'v Value, path: &str) -> Option<&'v Value> {
    path.split('.').try_fold(value, |node, segment| match node {
        Value::Object(map) => map.get(segment),
        Value::Array(items) => items.get(segment.parse::<usize>().ok()?),
        _ => None,
    })
}

/// Sets the value at a dotted `path` that exists.
fn data_set(value: &mut Value, path: &str, new: Value) {
    let mut node = value;
    for segment in path.split('.') {
        node = match node {
            Value::Object(map) => match map.get_mut(segment) {
                Some(next) => next,
                None => return,
            },
            Value::Array(items) => {
                match segment.parse::<usize>().ok().and_then(|i| items.get_mut(i)) {
                    Some(next) => next,
                    None => return,
                }
            }
            _ => return,
        };
    }
    *node = new;
}

/// Every value sent at the rule key `pattern` (`items.*.photo`), by concrete path.
pub(crate) fn sent_at(pattern: &str, input: &Value) -> Vec<(String, Value)> {
    fn expand(node: &Value, segments: &[&str], at: String, out: &mut Vec<(String, Value)>) {
        let Some((head, rest)) = segments.split_first() else {
            out.push((at, node.clone()));
            return;
        };
        let join = |key: &str| {
            if at.is_empty() {
                key.to_string()
            } else {
                format!("{at}.{key}")
            }
        };
        match (node, *head) {
            (Value::Array(items), "*") => {
                for (i, item) in items.iter().enumerate() {
                    expand(item, rest, join(&i.to_string()), out);
                }
            }
            (Value::Object(map), "*") => {
                for (key, item) in map {
                    expand(item, rest, join(key), out);
                }
            }
            (Value::Object(map), key) => {
                if let Some(item) = map.get(key) {
                    expand(item, rest, join(key), out);
                }
            }
            (Value::Array(items), index) => {
                if let Some(item) = index.parse::<usize>().ok().and_then(|i| items.get(i)) {
                    expand(item, rest, join(index), out);
                }
            }
            _ => {}
        }
    }
    let segments: Vec<&str> = pattern.split('.').collect();
    let mut out = Vec::new();
    expand(input, &segments, String::new(), &mut out);
    out
}

/// Where one upload field's value sits.
struct Target<'f> {
    field: &'f FieldBuilder,
    path: String,
}

/// Replaces every `{url}` in the form's upload fields by the stored file's path.
pub(crate) async fn fetch_into(
    surface: &Surface<'_>,
    form: &FormBuilder,
    input: &mut Map<String, Value>,
) -> ToolResult<()> {
    if !surface.call.files() {
        return Ok(());
    }
    let (fields, _) = surface.form_shape(form);
    let mut value = Value::Object(std::mem::take(input));
    let mut targets = Vec::new();
    for (key, field) in fields.iter().filter(|(_, f)| f.kind() == "upload") {
        for (path, sent) in sent_at(key, &value) {
            assert_placed(field, &path, &sent)?;
            targets.push((Target { field, path }, sent));
        }
    }
    let count: usize = targets.iter().map(|(_, v)| references(v)).sum();
    if count > MAX_REMOTE_PER_CALL {
        *input = into_map(value);
        return Err(agent_err!(
            "At most {MAX_REMOTE_PER_CALL} files may be sent as {{url}} in one call; this one has {count}."
        ));
    }
    for (target, sent) in targets {
        let resolved = match Box::pin(resolve(surface, &target, sent)).await {
            Ok(resolved) => resolved,
            Err(err) => {
                *input = into_map(value);
                return Err(err);
            }
        };
        data_set(&mut value, &target.path, resolved);
    }
    *input = into_map(value);
    Ok(())
}

fn into_map(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

fn assert_placed(field: &FieldBuilder, path: &str, value: &Value) -> ToolResult<()> {
    let multiple = field.is_multiple();
    if multiple && is_remote(value) {
        return Err(agent_err!(
            "{path}: a multiple field takes a list; send [{{url}}]."
        ));
    }
    if !placed(value, multiple, field.is_translatable()) {
        return Err(agent_err!(
            "{path}: send {{url}} as the value, in a list when the field is multiple, or per locale when it is translatable."
        ));
    }
    Ok(())
}

/// Whether `value` has the field's shape: a value, a list (multiple) or one per locale
/// (translatable); `{url}` only as a value.
fn placed(value: &Value, multiple: bool, translatable: bool) -> bool {
    if is_remote(value) {
        return !(multiple || translatable);
    }
    match value {
        Value::Array(items) if items.is_empty() => translatable || multiple,
        Value::Array(items) => {
            multiple
                && items
                    .iter()
                    .all(|e| is_remote(e) || !matches!(e, Value::Array(_) | Value::Object(_)))
        }
        Value::Object(map) if map.is_empty() => translatable,
        Value::Object(map) => translatable && map.values().all(|e| placed(e, multiple, false)),
        _ => true,
    }
}

fn references(value: &Value) -> usize {
    if is_remote(value) {
        return 1;
    }
    match value {
        Value::Array(items) => items.iter().map(references).sum(),
        Value::Object(map) => map.values().map(references).sum(),
        _ => 0,
    }
}

async fn resolve(surface: &Surface<'_>, target: &Target<'_>, value: Value) -> ToolResult {
    if is_remote(&value) {
        return Ok(Value::String(upload(surface, target, &value).await?));
    }
    match value {
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(Box::pin(resolve(surface, target, item)).await?);
            }
            Ok(Value::Array(out))
        }
        Value::Object(map) => {
            let mut out = Map::new();
            for (key, item) in map {
                out.insert(key, Box::pin(resolve(surface, target, item)).await?);
            }
            Ok(Value::Object(out))
        }
        other => Ok(other),
    }
}

/// Downloads one `{url}` within the field's size cap and accept list, and stores it as the
/// upload endpoint would: the stored path.
async fn upload(
    surface: &Surface<'_>,
    target: &Target<'_>,
    reference: &Value,
) -> ToolResult<String> {
    let refuse = |reason: ImportError| agent_err!("{}: {}", target.path, reason.message());
    let link = reference["url"].as_str().unwrap_or_default();
    let url = Url::parse(link)
        .ok()
        .filter(|u| {
            matches!(u.scheme(), "http" | "https") && u.host_str().is_some_and(|h| !h.is_empty())
        })
        .ok_or_else(|| refuse(ImportError::BlockedUrl))?;
    let page = surface.page;
    let config = upload_config(&page.registry, target.field.name())
        .ok_or_else(|| agent_err!("{}: this upload field is not on the page.", target.path))?;
    let disk = page
        .admin()
        .disk
        .as_deref()
        .ok_or_else(|| agent_err!("{}: uploads are not enabled.", target.path))?;
    let fetcher = surface
        .call
        .config
        .fetch_remote
        .as_ref()
        .ok_or_else(|| refuse(ImportError::DownloadFailed))?;
    let file = match fetcher.fetch(&url, config.max_size).await {
        Ok(file) => file,
        Err(RemoteError::Blocked) => return Err(refuse(ImportError::BlockedUrl)),
        Err(RemoteError::TooLarge) => return Err(refuse(ImportError::FileTooLarge)),
        Err(_) => return Err(refuse(ImportError::DownloadFailed)),
    };
    if file.bytes.is_empty() {
        return Err(refuse(ImportError::DownloadFailed));
    }
    if file.bytes.len() as u64 > config.max_size {
        return Err(refuse(ImportError::FileTooLarge));
    }
    let name = reference
        .get("name")
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty())
        .map_or_else(|| file_name(&url), String::from);
    let announced = file.content_type.as_deref().map(mime::from_header);
    let upload = Upload {
        field: target.field.name(),
        config: &config,
        announced: announced.as_deref(),
        name: &name,
    };
    match store_bytes(page, disk, &upload, file.bytes).await? {
        Ok(stored) => Ok(stored.path),
        Err(refused) => Err(agent_err!("{}: {refused}", target.path)),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_remote_reference_is_a_url_with_an_optional_name_only() {
        assert!(is_remote(&json!({ "url": "https://e.com/a.png" })));
        assert!(is_remote(
            &json!({ "url": "https://e.com/a.png", "name": "a.png" })
        ));
        assert!(!is_remote(
            &json!({ "url": "https://e.com/a.png", "name": 3 })
        ));
        assert!(!is_remote(
            &json!({ "url": "https://e.com/a.png", "path": "x" })
        ));
        assert!(!is_remote(&json!("https://e.com/a.png")));
    }

    #[test]
    fn references_must_match_the_field_shape() {
        let url = json!({ "url": "https://e.com/a.png" });
        assert!(placed(&url, false, false));
        assert!(!placed(&url, true, false));
        assert!(placed(&json!([url, "stored.png"]), true, false));
        assert!(!placed(&json!([url]), false, false));
        assert!(placed(&json!({ "en": url }), false, true));
        assert!(!placed(&json!({ "en": url }), false, false));
        assert!(!placed(&json!([[url]]), true, false));
    }

    #[test]
    fn sent_values_expand_row_wildcards() {
        let input = json!({ "items": [{ "photo": "a" }, { "title": "b" }, { "photo": "c" }] });
        let found = sent_at("items.*.photo", &input);
        assert_eq!(
            found,
            vec![
                ("items.0.photo".into(), json!("a")),
                ("items.2.photo".into(), json!("c"))
            ]
        );
        let mut input = input;
        data_set(&mut input, "items.2.photo", json!("stored"));
        assert_eq!(data_get(&input, "items.2.photo"), Some(&json!("stored")));
    }
}
