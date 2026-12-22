//! The wire contract as Rust types, generated from
//! `packages/contracts/structure.schema.json`.
//!
//! [`Node`] is the typed counterpart of the DSL's [`crate::dsl::Node`]: its `options` are
//! typed per `kind` wherever the schema refines that kind, and the shared container
//! options type the rest. The DSL still builds `dsl::Node`; [`crate::dsl::Node::to_typed`]
//! converts one, so the compiler checks code that reads a tree.
//!
//! `generated.rs` is checked in and must not be edited by hand. After a schema change run
//! `UPDATE_FIXTURES=1 cargo +stable test --test wire` and review the diff; a plain run fails
//! while the file is stale.

#[rustfmt::skip]
mod generated;

pub use generated::*;

use serde::Deserialize;
use serde_json::Value;

/// Why a JSON tree does not fit the typed wire model.
#[derive(Debug, thiserror::Error)]
pub enum WireError {
    /// The tree does not deserialize into the typed model.
    #[error("the node does not match the wire contract: {0}")]
    Decode(#[source] serde_json::Error),
    /// The typed model failed to serialize.
    #[error("the typed node failed to serialize: {0}")]
    Encode(#[source] serde_json::Error),
    /// Re-serializing the typed node gives different JSON: the model drops or reshapes data.
    #[error("the typed wire model changes the node at `{path}`")]
    Lossy { path: String },
}

impl Node {
    /// Types a JSON wire tree.
    ///
    /// # Errors
    /// [`WireError::Decode`] when the tree breaks the contract's shape.
    pub fn from_value(value: &Value) -> Result<Self, WireError> {
        Self::deserialize(value).map_err(WireError::Decode)
    }

    /// The node as JSON.
    ///
    /// # Errors
    /// [`WireError::Encode`] when serialization fails.
    pub fn to_value(&self) -> Result<Value, WireError> {
        serde_json::to_value(self).map_err(WireError::Encode)
    }

    /// Types `value` and checks that serializing it back gives the same JSON.
    ///
    /// # Errors
    /// [`WireError::Decode`] on a shape the contract rejects, [`WireError::Lossy`] when
    /// the typed model would not carry the tree unchanged.
    pub fn round_trip(value: &Value) -> Result<Self, WireError> {
        let node = Self::from_value(value)?;
        let back = node.to_value()?;
        match first_difference(value, &back, String::new()) {
            Some(path) => Err(WireError::Lossy { path }),
            None => Ok(node),
        }
    }
}

impl crate::dsl::Node {
    /// This node as the typed wire model.
    ///
    /// # Errors
    /// [`WireError::Decode`] when the built tree breaks the contract's shape.
    pub fn to_typed(&self) -> Result<Node, WireError> {
        Node::from_value(&self.to_value())
    }
}

/// The JSON pointer of the first place `a` and `b` differ.
fn first_difference(a: &Value, b: &Value, path: String) -> Option<String> {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let keys = x.keys().chain(y.keys().filter(|k| !x.contains_key(*k)));
            keys.into_iter().find_map(|k| match (x.get(k), y.get(k)) {
                (Some(l), Some(r)) => first_difference(l, r, format!("{path}/{k}")),
                _ => Some(format!("{path}/{k}")),
            })
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => x
            .iter()
            .zip(y)
            .enumerate()
            .find_map(|(i, (l, r))| first_difference(l, r, format!("{path}/{i}"))),
        _ if a == b => None,
        _ => Some(path),
    }
}

/// Deserializes a present key as `Some`, even when its value is JSON `null`, so an
/// optional any-typed key keeps `"value": null` instead of dropping it.
pub(crate) fn present<'de, D: serde::Deserializer<'de>, T: serde::Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

/// Serde helpers for an optional, nullable key: absent is `None`, `null` is `Some(None)`.
pub(crate) mod double_option {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[allow(clippy::ref_option, reason = "serde `with` passes `&Option<_>`")]
    pub fn serialize<S: Serializer, T: Serialize>(
        value: &Option<Option<T>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match value {
            Some(inner) => inner.serialize(serializer),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
        deserializer: D,
    ) -> Result<Option<Option<T>>, D::Error> {
        Option::<T>::deserialize(deserializer).map(Some)
    }
}
