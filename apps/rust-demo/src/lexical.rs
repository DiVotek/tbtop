//! Lexical editor states (what a `richtext` field stores), for seeds and empty records.

use serde_json::{Value, json};

/// A paragraph node holding `text`.
pub fn paragraph(text: &str) -> Value {
    json!({
        "type": "paragraph", "version": 1, "direction": null, "format": "", "indent": 0,
        "children": [{
            "type": "text", "version": 1, "text": text, "detail": 0, "format": 0,
            "mode": "normal", "style": "",
        }],
    })
}

/// An embedded block (`kind` declared by the field's `embeds`).
pub fn embed(id: &str, kind: &str, data: Value) -> Value {
    json!({ "type": "embed", "version": 1, "id": id, "kind": kind, "data": data })
}

/// A document of these block nodes.
pub fn document(children: impl IntoIterator<Item = Value>) -> Value {
    json!({
        "root": {
            "type": "root", "version": 1, "direction": null, "format": "", "indent": 0,
            "children": children.into_iter().collect::<Vec<_>>(),
        },
    })
}

/// A document of one paragraph (empty for `""`).
pub fn text(text: &str) -> Value {
    document([paragraph(text)])
}
