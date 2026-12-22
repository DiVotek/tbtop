//! Reading schema fragments: keywords, unions, tags, refs and types.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use super::builder::{ASSERTIONS, STRUCTURAL, VARIANT_NAMES};
use super::ir::{Matcher, NODE, Result, Ty};
use super::names::pascal;

pub(super) fn kind_matchers(kind: &Value, ptr: &str) -> Result<Vec<Matcher>> {
    if let Some(c) = kind.get("const").and_then(Value::as_str) {
        return Ok(vec![Matcher::Exact(c.to_owned())]);
    }
    if let Some(values) = kind.get("enum").and_then(Value::as_array) {
        return values
            .iter()
            .map(|v| {
                v.as_str()
                    .map(|s| Matcher::Exact(s.to_owned()))
                    .ok_or_else(|| format!("{ptr}: non-string kind {v}"))
            })
            .collect();
    }
    if let Some(pattern) = kind.get("pattern").and_then(Value::as_str) {
        let literal = pattern
            .strip_prefix('^')
            .filter(|l| {
                l.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == ':' || c == '-' || c == '_')
            })
            .ok_or_else(|| {
                format!("{ptr}: only `^literal` kind patterns are supported, got `{pattern}`")
            })?;
        return Ok(vec![Matcher::Prefix(literal.to_owned())]);
    }
    Err(format!(
        "{ptr}: kind refinement matches neither const, enum nor pattern"
    ))
}

pub(super) fn check_keywords<'v>(s: &'v Value, ptr: &str) -> Result<&'v Map<String, Value>> {
    let obj = s
        .as_object()
        .ok_or_else(|| format!("{ptr}: schema is not an object"))?;
    for key in obj.keys() {
        let known = STRUCTURAL.contains(&key.as_str())
            || ASSERTIONS.contains(&key.as_str())
            || (ptr == "#"
                && ["$schema", "$id", "version", "title", "$defs"].contains(&key.as_str()));
        if !known {
            return Err(format!(
                "{ptr}: unsupported schema keyword `{key}` — teach tests/wire_codegen about it"
            ));
        }
    }
    if let Some(Value::Array(all)) = obj.get("allOf") {
        let conditional = all.iter().all(|a| {
            a.as_object().is_some_and(|o| {
                o.keys()
                    .all(|k| ["if", "then", "else"].contains(&k.as_str()))
            })
        });
        if !conditional && ptr != "#/$defs/node" {
            return Err(format!("{ptr}: allOf that merges schemas is not supported"));
        }
    }
    Ok(obj)
}

/// The branches of a type-producing `oneOf`/`anyOf`. Next to `type`/`properties` a
/// union of typeless branches only asserts (e.g. "at least one of"), so it is skipped.
pub(super) fn union_branches<'v>(
    obj: &'v Map<String, Value>,
    ptr: &str,
) -> Result<Option<(&'static str, &'v [Value])>> {
    let (kw, union) = match (obj.get("oneOf"), obj.get("anyOf")) {
        (Some(_), Some(_)) => return Err(format!("{ptr}: both oneOf and anyOf")),
        (Some(u), None) => ("oneOf", u),
        (None, Some(u)) => ("anyOf", u),
        (None, None) => return Ok(None),
    };
    let union = union
        .as_array()
        .ok_or_else(|| format!("{ptr}: union is not an array"))?;
    let typeless = union.iter().all(|b| {
        b.as_object().is_some_and(|o| {
            !["type", "$ref", "const", "enum"]
                .iter()
                .any(|k| o.contains_key(*k))
        })
    });
    if typeless
        && (obj.contains_key("type")
            || obj.contains_key("properties")
            || union.iter().all(|b| b.get("properties").is_none()))
    {
        return Ok(None);
    }
    if obj.contains_key("type") || obj.contains_key("properties") {
        return Err(format!(
            "{ptr}: a typed union next to type/properties is not supported"
        ));
    }
    Ok(Some((kw, union.as_slice())))
}

/// A property every branch requires as a distinct string `const`: the serde tag.
pub(super) fn discriminator(branches: &[Value]) -> Option<String> {
    let first = branches.first()?;
    let required = first.get("required")?.as_array()?;
    required
        .iter()
        .filter_map(Value::as_str)
        .find_map(|candidate| {
            let mut seen = BTreeSet::new();
            branches
                .iter()
                .all(|b| {
                    b.get("type") == Some(&Value::from("object"))
                        && b.get("required")
                            .and_then(Value::as_array)
                            .is_some_and(|r| r.iter().any(|x| x == candidate))
                        && b["properties"][candidate]["const"]
                            .as_str()
                            .is_some_and(|c| seen.insert(c.to_owned()))
                })
                .then(|| candidate.to_owned())
        })
}

pub(super) fn variant_name(branch: &Value, ptr: &str, index: usize) -> String {
    if let Some((_, n)) = VARIANT_NAMES.iter().find(|(p, _)| *p == ptr) {
        return (*n).to_owned();
    }
    if let Some(r) = branch.get("$ref").and_then(Value::as_str) {
        return pascal(r.trim_start_matches("#/$defs/"));
    }
    if let Some(c) = branch.get("const").and_then(Value::as_str) {
        return pascal(c);
    }
    match branch.get("type").and_then(Value::as_str) {
        Some(t) => pascal(t),
        None => format!("Variant{index}"),
    }
}

pub(super) fn ref_type(r: &Value, defs: &Map<String, Value>, ptr: &str) -> Result<Ty> {
    let target = r
        .as_str()
        .and_then(|r| r.strip_prefix("#/$defs/"))
        .ok_or_else(|| format!("{ptr}: only #/$defs/ refs are supported"))?;
    let def = defs
        .get(target)
        .ok_or_else(|| format!("{ptr}: unknown ref `{target}`"))?;
    let named = Ty::Named(if target == "node" {
        NODE.to_owned()
    } else {
        pascal(target)
    });
    let nullable = def.get("oneOf").and_then(Value::as_array).is_some_and(|b| {
        b.iter()
            .any(|x| x.get("type") == Some(&Value::from("null")))
    });
    Ok(if nullable {
        Ty::Nullable(Box::new(named))
    } else {
        named
    })
}

pub(super) fn types_of(obj: &Map<String, Value>, ptr: &str) -> Result<(Vec<String>, bool)> {
    let types: Vec<String> = match obj.get("type") {
        None => Vec::new(),
        Some(Value::String(t)) => vec![t.clone()],
        Some(Value::Array(ts)) => ts
            .iter()
            .map(|t| {
                t.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("{ptr}: bad type list"))
            })
            .collect::<Result<_>>()?,
        Some(other) => return Err(format!("{ptr}: bad type {other}")),
    };
    let nullable = types.iter().any(|t| t == "null");
    let rest: Vec<String> = types.into_iter().filter(|t| t != "null").collect();
    if nullable && rest.is_empty() {
        return Err(format!(
            "{ptr}: a bare null type is only supported inside a union"
        ));
    }
    Ok((rest, nullable))
}

pub(super) fn string_list(v: Option<&Value>, ptr: &str) -> Result<Vec<String>> {
    match v {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|i| {
                i.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("{ptr}: required is not strings"))
            })
            .collect(),
        Some(_) => Err(format!("{ptr}: required is not an array")),
    }
}
