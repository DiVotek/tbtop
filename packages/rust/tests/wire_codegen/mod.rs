//! Generates `src/wire/generated.rs` from `packages/contracts/structure.schema.json`.
//!
//! typify cannot read this schema (it panics on the `if`/`then` kind refinements the
//! node grammar is built from), so this small generator covers exactly the dialect the
//! schema uses and fails on any keyword it does not know.

mod builder;
mod cycles;
mod emit;
mod ir;
mod names;
mod node;
mod schema;

use serde_json::Value;

/// The Rust source for the schema, or why the generator cannot type it.
pub fn generate(schema: &Value) -> Result<String, String> {
    let defs = builder::Builder::new(schema)?.build()?;
    Ok(emit::emit(&defs))
}
