//! Laravel's dot-path helpers over a decoded JSON body (`Arr::get/has/set`, wildcard
//! expansion) and the input middleware the validator runs first (`TrimStrings`,
//! `ConvertEmptyStringsToNull`).

use serde_json::{Map, Value};

/// Keys `TrimStrings` never trims (Laravel's `TrimStrings::$neverTrim`).
pub const NEVER_TRIM: [&str; 3] = ["current_password", "password", "password_confirmation"];

/// Laravel's `TrimStrings` then `ConvertEmptyStringsToNull` over a whole request body.
/// Password keys keep their whitespace; a Lexical editor state is left as written.
pub fn normalize(data: &Map<String, Value>) -> Map<String, Value> {
    data.iter()
        .map(|(k, v)| (k.clone(), normalize_value(v, k)))
        .collect()
}

fn normalize_value(value: &Value, key: &str) -> Value {
    match value {
        Value::String(s) => {
            let kept = if NEVER_TRIM.contains(&key) {
                s.as_str()
            } else {
                trim(s)
            };
            if kept.is_empty() {
                Value::Null
            } else {
                Value::String(kept.to_string())
            }
        }
        Value::Array(items) => Value::Array(
            items
                .iter()
                .enumerate()
                .map(|(i, v)| normalize_value(v, &i.to_string()))
                .collect(),
        ),
        Value::Object(map) if !is_editor_state(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), normalize_value(v, k)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Laravel's `Str::trim`: whitespace plus BOM, zero-width space and LTR mark.
fn trim(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || matches!(c, '\u{feff}' | '\u{200b}' | '\u{200e}'))
}

/// A Lexical editor state: a richtext value, whose text nodes keep their spacing.
fn is_editor_state(map: &Map<String, Value>) -> bool {
    map.get("root")
        .and_then(|root| root.get("type"))
        .and_then(Value::as_str)
        == Some("root")
}

fn child<'a>(value: &'a Value, segment: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => map.get(segment),
        Value::Array(items) => segment.parse::<usize>().ok().and_then(|i| items.get(i)),
        _ => None,
    }
}

/// `Arr::get` for a dot path; `None` when any segment is missing.
pub fn get<'a>(data: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    let mut segments = key.split('.');
    let mut current = data.get(segments.next()?)?;
    for segment in segments {
        current = child(current, segment)?;
    }
    Some(current)
}

/// `Arr::has`: the key exists, even when its value is null.
pub fn has(data: &Map<String, Value>, key: &str) -> bool {
    get(data, key).is_some()
}

/// `sections.*.heading` → the concrete keys present in the data (arrays and objects).
pub fn expand_key(data: &Map<String, Value>, key: &str) -> Vec<String> {
    let segments: Vec<&str> = key.split('.').collect();
    let Some(star) = segments.iter().position(|s| *s == "*") else {
        return vec![key.to_string()];
    };
    let head = segments[..star].join(".");
    let tail = &segments[star + 1..];
    let children: Vec<String> = match (star, get(data, &head)) {
        (0, _) => data.keys().cloned().collect(),
        (_, Some(Value::Array(items))) => (0..items.len()).map(|i| i.to_string()).collect(),
        (_, Some(Value::Object(map))) => map.keys().cloned().collect(),
        _ => return Vec::new(),
    };
    children
        .into_iter()
        .flat_map(|child| {
            let mut parts: Vec<&str> = segments[..star].to_vec();
            parts.push(&child);
            parts.extend_from_slice(tail);
            expand_key(data, &parts.join("."))
        })
        .collect()
}

/// `Arr::set` for a dot path, creating arrays for numeric segments (padded with null).
pub fn set(target: &mut Map<String, Value>, key: &str, value: Value) {
    let segments: Vec<&str> = key.split('.').collect();
    let Some((first, rest)) = segments.split_first() else {
        return;
    };
    if rest.is_empty() {
        target.insert((*first).to_string(), value);
        return;
    }
    let slot = target
        .entry((*first).to_string())
        .or_insert_with(|| container_for(rest[0]));
    set_in(slot, rest, value);
}

fn set_in(slot: &mut Value, segments: &[&str], value: Value) {
    let Some((segment, rest)) = segments.split_first() else {
        *slot = value;
        return;
    };
    if !slot.is_object() && !slot.is_array() {
        *slot = container_for(segment);
    }
    let next = match slot {
        Value::Object(map) => map
            .entry((*segment).to_string())
            .or_insert_with(|| rest.first().map_or(Value::Null, |s| container_for(s))),
        Value::Array(items) => {
            let Ok(index) = segment.parse::<usize>() else {
                return;
            };
            if items.len() <= index {
                items.resize(index + 1, Value::Null);
            }
            &mut items[index]
        }
        _ => return,
    };
    if rest.is_empty() {
        *next = value;
    } else {
        if next.is_null() {
            *next = container_for(rest[0]);
        }
        set_in(next, rest, value);
    }
}

fn container_for(segment: &str) -> Value {
    if !segment.is_empty() && segment.bytes().all(|b| b.is_ascii_digit()) {
        Value::Array(Vec::new())
    } else {
        Value::Object(Map::new())
    }
}

/// The keys the patterns declare, values as-is: `withoutValidation()` keeps the shape,
/// not the verdict (Node's `declaredKeysOnly`).
pub fn declared_keys_only<'a>(
    data: &Map<String, Value>,
    patterns: impl IntoIterator<Item = &'a str>,
) -> Map<String, Value> {
    let keys: Vec<String> = patterns
        .into_iter()
        .flat_map(|p| expand_key(data, p))
        .collect();
    let containers: std::collections::HashSet<String> = keys
        .iter()
        .flat_map(|key| {
            let parts: Vec<&str> = key.split('.').collect();
            (1..parts.len())
                .map(|n| parts[..n].join("."))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut picked = Map::new();
    for key in keys.iter().filter(|k| has(data, k)) {
        if !containers.contains(key) {
            set(
                &mut picked,
                key,
                get(data, key).cloned().unwrap_or(Value::Null),
            );
        } else if get(&picked, key).is_none() {
            set(&mut picked, key, Value::Array(Vec::new()));
        }
    }
    picked
}

/// Laravel's fallback attribute name: snake_case, underscores as spaces.
pub fn humanize(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 4);
    let mut prev: Option<char> = None;
    for c in key.chars() {
        if c.is_ascii_uppercase()
            && prev.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit())
        {
            out.push(' ');
        }
        out.push(if c == '_' {
            ' '
        } else {
            c.to_ascii_lowercase()
        });
        prev = Some(c);
    }
    out
}
