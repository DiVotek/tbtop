//! A richtext value an agent wrote is checked before anything runs: the editor drops
//! unknown nodes and fails on missing keys, so a document it could not open is refused.

use serde_json::{Map, Value};

use crate::dsl::FieldBuilder;

use super::files::sent_at;
use super::surface::RICHTEXT_NODE_TYPES;
use super::{ToolResult, agent_err};

const ELEMENT: &[&str] = &["children", "format", "indent", "direction"];
const TEXT: &[&str] = &["text", "format", "detail", "mode", "style"];

/// The keys Lexical reads on import, by node type.
fn needs_of(kind: &str) -> Option<Vec<&'static str>> {
    let with = |extra: &[&'static str]| [ELEMENT, extra].concat();
    Some(match kind {
        "paragraph" | "quote" | "code" | "table" | "tablerow" => ELEMENT.to_vec(),
        "text" | "tab" | "code-highlight" => TEXT.to_vec(),
        "linebreak" | "horizontalrule" => Vec::new(),
        "heading" => with(&["tag"]),
        "list" => with(&["listType", "start"]),
        "listitem" => with(&["value"]),
        "link" | "autolink" => with(&["url"]),
        "tablecell" => with(&["headerState"]),
        "embed" => vec!["id", "kind", "data", "version"],
        "image" => vec!["mediaId", "src", "alt", "version"],
        _ => return None,
    })
}

/// Checks every document sent for `field` at `key`: one per locale when translatable.
pub(crate) fn assert_documents(field: &FieldBuilder, key: &str, input: &Value) -> ToolResult<()> {
    let translatable = field.is_translatable();
    let mut documents = Vec::new();
    if translatable {
        documents.extend(sent_at(&format!("{key}.*"), input));
    }
    for (path, value) in sent_at(key, input) {
        if !translatable || !value.is_object() {
            documents.push((path, value));
        }
    }
    for (path, value) in documents {
        assert_document(&path, &value)?;
    }
    Ok(())
}

/// A Lexical editor state `{root: {type: "root", ...}}`; `null` is an empty editor.
fn assert_document(key: &str, value: &Value) -> ToolResult<()> {
    if value.is_null() {
        return Ok(());
    }
    let root = value
        .get("root")
        .and_then(Value::as_object)
        .filter(|root| root.get("type").and_then(Value::as_str) == Some("root"))
        .ok_or_else(|| {
            agent_err!("{key}: richtext must be a Lexical editor state {{root: {{...}}}}.")
        })?;
    assert_node(key, root, "root", ELEMENT)
}

fn assert_node(key: &str, node: &Map<String, Value>, at: &str, needs: &[&str]) -> ToolResult<()> {
    let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
    for need in needs {
        let present = match node.get(*need) {
            Some(value) => *need != "children" || value.is_array(),
            None => false,
        };
        if !present {
            return Err(agent_err!(
                "{key}: richtext node \"{kind}\" at {at} needs {need}."
            ));
        }
    }
    let children = node
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    for (i, raw) in children.enumerate() {
        let path = format!("{at}.children[{i}]");
        let child = raw.as_object();
        let Some(child_type) = child.and_then(|c| c.get("type")).and_then(Value::as_str) else {
            return Err(agent_err!("{key}: richtext node at {path} needs type."));
        };
        let Some(child_needs) = needs_of(child_type) else {
            return Err(agent_err!(
                "{key}: unknown richtext node \"{child_type}\" at {path}; allowed: {}.",
                RICHTEXT_NODE_TYPES.join(", ")
            ));
        };
        if let Some(child) = child {
            assert_node(key, child, &path, &child_needs)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::server::mcp::ToolError;

    fn paragraph(children: Value) -> Value {
        json!({ "type": "paragraph", "children": children, "format": "", "indent": 0, "direction": null })
    }

    fn doc(children: Value) -> Value {
        json!({ "root": { "type": "root", "children": children, "format": "", "indent": 0, "direction": null } })
    }

    fn message(result: ToolResult<()>) -> String {
        match result {
            Err(ToolError::Agent(m)) => m,
            other => panic!("expected an agent error, got {other:?}"),
        }
    }

    #[test]
    fn a_document_the_editor_could_open_passes() {
        let text = json!({ "type": "text", "text": "Hi", "format": 0, "detail": 0, "mode": "normal", "style": "" });
        assert!(assert_document("body", &doc(json!([paragraph(json!([text]))]))).is_ok());
        assert!(assert_document("body", &Value::Null).is_ok());
    }

    #[test]
    fn missing_keys_unknown_nodes_and_a_bare_string_are_refused() {
        assert!(
            message(assert_document("body", &json!("<p>Hi</p>"))).contains("Lexical editor state")
        );
        let missing = doc(json!([{ "type": "paragraph", "children": [] }]));
        assert!(message(assert_document("body", &missing)).contains("needs format"));
        let unknown = doc(json!([{ "type": "video" }]));
        assert!(
            message(assert_document("body", &unknown)).contains("unknown richtext node \"video\"")
        );
    }
}
