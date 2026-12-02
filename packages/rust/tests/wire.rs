//! The typed wire model (`tbtop_admin::wire`) against the contract.

mod wire_codegen;

use std::path::PathBuf;

use serde_json::Value;
use tbtop_admin::wire;

fn contracts_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("packages dir")
        .join("contracts")
}

fn read_json(path: PathBuf) -> Value {
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {}: {e}", path.display()))
}

/// `src/wire/generated.rs` matches the schema. Regenerate with
/// `UPDATE_FIXTURES=1 cargo +stable test --test wire` and review the diff.
#[test]
fn generated_wire_model_is_fresh() {
    let schema = read_json(contracts_dir().join("structure.schema.json"));
    let source = wire_codegen::generate(&schema).unwrap_or_else(|e| panic!("codegen: {e}"));
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/wire/generated.rs");
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        std::fs::write(&path, &source).expect("write generated.rs");
        return;
    }
    let current = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        current == source,
        "src/wire/generated.rs is stale against structure.schema.json: run \
         `UPDATE_FIXTURES=1 cargo +stable test --test wire` and review the diff"
    );
}

#[test]
fn php_kitchen_sink_fixture_round_trips_through_the_typed_model() {
    let fixture = read_json(contracts_dir().join("fixtures/kitchen-sink.json"));
    let node = wire::Node::round_trip(&fixture).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(node.kind(), "stack");
}

#[test]
fn dsl_nodes_convert_to_kind_typed_options() {
    use tbtop_admin::prelude::*;

    let s = S::new();
    let slider = s.slider("volume").min(0).max(10).into_node();
    let wire::Node::Slider(typed) = slider.to_typed().expect("typed slider") else {
        panic!("a slider types as Node::Slider");
    };
    assert_eq!(typed.options.max, Some(10.into()));
    assert_eq!(typed.name.as_deref(), Some("volume"));

    let text = s.text("title").label("Title").required().into_node();
    let wire::Node::Generic(typed) = text.to_typed().expect("typed text") else {
        panic!("kinds the schema does not refine type as Node::Generic");
    };
    assert_eq!(typed.options.label.as_deref(), Some("Title"));
    assert_eq!(
        typed.options.constraints.and_then(|c| c.required),
        Some(true)
    );
}

#[test]
fn the_typed_model_rejects_shapes_the_contract_rejects() {
    let rejects = |tree: Value, why: &str| {
        let err = wire::Node::from_value(&tree).expect_err(why);
        assert!(matches!(err, wire::WireError::Decode(_)), "{why}: {err}");
    };
    rejects(
        serde_json::json!({ "kind": "table", "options": { "name": "posts" }, "meta": {} }),
        "a table needs columns",
    );
    rejects(
        serde_json::json!({ "kind": "section", "options": { "bogus": 1 }, "meta": {} }),
        "section options are closed",
    );
    rejects(
        serde_json::json!({ "kind": "text", "options": {}, "meta": { "hiddenIf": { "op": "like", "field": "a" } } }),
        "condition ops are a closed set",
    );
    rejects(
        serde_json::json!({ "kind": "text", "options": {}, "meta": {}, "extra": true }),
        "the envelope is closed",
    );
    rejects(
        serde_json::json!({
            "kind": "action",
            "options": { "spec": { "type": "teleport" } },
            "meta": {}
        }),
        "action specs are tagged by type",
    );
}

#[test]
fn effects_type_as_a_tagged_union() {
    let effects: wire::Effects = serde_json::from_value(serde_json::json!([
        { "kind": "notify", "message": "Saved", "level": "success" },
        { "kind": "closeModal" }
    ]))
    .expect("effects");
    assert!(matches!(
        &effects[0],
        wire::Effect::Notify(n) if n.level == Some(wire::EffectNotifyLevel::Success)
    ));
    assert_eq!(
        serde_json::to_value(&effects[1]).expect("serialize"),
        serde_json::json!({ "kind": "closeModal" })
    );
}
