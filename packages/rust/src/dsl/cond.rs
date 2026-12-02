//! Client-evaluated visibility/disabled/required conditions.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Condition AST matching `structure.schema.json#/$defs/condition`.
///
/// Serialized with an `op` tag: `{"op":"eq","field":"status","value":"draft"}`,
/// `{"op":"all","conds":[...]}`, `{"op":"not","cond":{...}}`, `{"op":"server"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Cond {
    /// `field == value`.
    Eq { field: String, value: Value },
    /// `field != value`.
    Neq { field: String, value: Value },
    /// `field > value`.
    Gt { field: String, value: Value },
    /// `field >= value`.
    Gte { field: String, value: Value },
    /// `field < value`.
    Lt { field: String, value: Value },
    /// `field <= value`.
    Lte { field: String, value: Value },
    /// `field` is one of `value` (always a JSON array; build it with [`Cond::is_in`]).
    In { field: String, value: Value },
    /// `field` is none of `value` (always a JSON array; build it with [`Cond::not_in`]).
    NotIn { field: String, value: Value },
    /// `field` is empty (`null`, `""`, `[]`).
    Empty { field: String },
    /// `field` is not empty.
    NotEmpty { field: String },
    /// `field` is truthy.
    Truthy { field: String },
    /// Every sub-condition holds.
    All { conds: Vec<Cond> },
    /// At least one sub-condition holds.
    Any { conds: Vec<Cond> },
    /// The sub-condition does not hold.
    Not { cond: Box<Cond> },
    /// Resolved on the server only.
    Server,
}

/// Comparison operator of the PHP/TS shorthand (`=`, `!=`, `>`, `in`, `not empty`, ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CmpOp {
    /// `=`
    Eq,
    /// `!=`
    Neq,
    /// `>`
    Gt,
    /// `>=`
    Gte,
    /// `<`
    Lt,
    /// `<=`
    Lte,
    /// `in`
    In,
    /// `not in`
    NotIn,
    /// `empty`
    Empty,
    /// `not empty`
    NotEmpty,
    /// `truthy`
    Truthy,
}

/// Error returned when parsing an unknown shorthand operator.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown condition operator \"{0}\"")]
pub struct UnknownCmpOp(pub String);

impl FromStr for CmpOp {
    type Err = UnknownCmpOp;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s {
            "=" => Self::Eq,
            "!=" => Self::Neq,
            ">" => Self::Gt,
            ">=" => Self::Gte,
            "<" => Self::Lt,
            "<=" => Self::Lte,
            "in" => Self::In,
            "not in" => Self::NotIn,
            "empty" => Self::Empty,
            "not empty" => Self::NotEmpty,
            "truthy" => Self::Truthy,
            other => return Err(UnknownCmpOp(other.to_string())),
        })
    }
}

fn into_list(v: Value) -> Value {
    match v {
        Value::Array(_) => v,
        Value::Null => Value::Array(Vec::new()),
        other => Value::Array(vec![other]),
    }
}

impl Cond {
    /// `field == value`.
    pub fn equals(field: impl Into<String>, value: impl Into<Value>) -> Self {
        Self::Eq {
            field: field.into(),
            value: value.into(),
        }
    }

    /// `field != value`.
    pub fn not_equals(field: impl Into<String>, value: impl Into<Value>) -> Self {
        Self::Neq {
            field: field.into(),
            value: value.into(),
        }
    }

    /// `field > value`.
    pub fn gt(field: impl Into<String>, value: impl Into<Value>) -> Self {
        Self::Gt {
            field: field.into(),
            value: value.into(),
        }
    }

    /// `field >= value`.
    pub fn gte(field: impl Into<String>, value: impl Into<Value>) -> Self {
        Self::Gte {
            field: field.into(),
            value: value.into(),
        }
    }

    /// `field < value`.
    pub fn lt(field: impl Into<String>, value: impl Into<Value>) -> Self {
        Self::Lt {
            field: field.into(),
            value: value.into(),
        }
    }

    /// `field <= value`.
    pub fn lte(field: impl Into<String>, value: impl Into<Value>) -> Self {
        Self::Lte {
            field: field.into(),
            value: value.into(),
        }
    }

    /// `field` is one of `values`.
    pub fn is_in(
        field: impl Into<String>,
        values: impl IntoIterator<Item = impl Into<Value>>,
    ) -> Self {
        Self::In {
            field: field.into(),
            value: Value::Array(values.into_iter().map(Into::into).collect()),
        }
    }

    /// `field` is none of `values`.
    pub fn not_in(
        field: impl Into<String>,
        values: impl IntoIterator<Item = impl Into<Value>>,
    ) -> Self {
        Self::NotIn {
            field: field.into(),
            value: Value::Array(values.into_iter().map(Into::into).collect()),
        }
    }

    /// `field` is empty.
    pub fn empty(field: impl Into<String>) -> Self {
        Self::Empty {
            field: field.into(),
        }
    }

    /// `field` is not empty.
    pub fn not_empty(field: impl Into<String>) -> Self {
        Self::NotEmpty {
            field: field.into(),
        }
    }

    /// `field` is truthy.
    pub fn truthy(field: impl Into<String>) -> Self {
        Self::Truthy {
            field: field.into(),
        }
    }

    /// Every condition holds.
    pub fn all(conds: impl IntoIterator<Item = Cond>) -> Self {
        Self::All {
            conds: conds.into_iter().collect(),
        }
    }

    /// At least one condition holds.
    pub fn any(conds: impl IntoIterator<Item = Cond>) -> Self {
        Self::Any {
            conds: conds.into_iter().collect(),
        }
    }

    /// Negates a condition (also available as `!cond`).
    pub fn negate(cond: Cond) -> Self {
        Self::Not {
            cond: Box::new(cond),
        }
    }

    /// A condition resolved on the server.
    pub fn server() -> Self {
        Self::Server
    }

    /// Builds a field comparison from a typed operator; list operators accept a scalar or an array.
    pub fn compare(field: impl Into<String>, op: CmpOp, value: impl Into<Value>) -> Self {
        let field = field.into();
        let value = value.into();
        match op {
            CmpOp::Eq => Self::Eq { field, value },
            CmpOp::Neq => Self::Neq { field, value },
            CmpOp::Gt => Self::Gt { field, value },
            CmpOp::Gte => Self::Gte { field, value },
            CmpOp::Lt => Self::Lt { field, value },
            CmpOp::Lte => Self::Lte { field, value },
            CmpOp::In => Self::In {
                field,
                value: into_list(value),
            },
            CmpOp::NotIn => Self::NotIn {
                field,
                value: into_list(value),
            },
            CmpOp::Empty => Self::Empty { field },
            CmpOp::NotEmpty => Self::NotEmpty { field },
            CmpOp::Truthy => Self::Truthy { field },
        }
    }

    /// Wire name of the operator (`eq`, `notIn`, `all`, ...).
    pub fn op(&self) -> Option<&str> {
        Some(match self {
            Self::Eq { .. } => "eq",
            Self::Neq { .. } => "neq",
            Self::Gt { .. } => "gt",
            Self::Gte { .. } => "gte",
            Self::Lt { .. } => "lt",
            Self::Lte { .. } => "lte",
            Self::In { .. } => "in",
            Self::NotIn { .. } => "notIn",
            Self::Empty { .. } => "empty",
            Self::NotEmpty { .. } => "notEmpty",
            Self::Truthy { .. } => "truthy",
            Self::All { .. } => "all",
            Self::Any { .. } => "any",
            Self::Not { .. } => "not",
            Self::Server => "server",
        })
    }

    /// The compared field, for field comparisons.
    pub fn field(&self) -> Option<&str> {
        match self {
            Self::Eq { field, .. }
            | Self::Neq { field, .. }
            | Self::Gt { field, .. }
            | Self::Gte { field, .. }
            | Self::Lt { field, .. }
            | Self::Lte { field, .. }
            | Self::In { field, .. }
            | Self::NotIn { field, .. }
            | Self::Empty { field }
            | Self::NotEmpty { field }
            | Self::Truthy { field } => Some(field),
            Self::All { .. } | Self::Any { .. } | Self::Not { .. } | Self::Server => None,
        }
    }

    /// The compared value as it appears on the wire (a JSON array for `in`/`notIn`).
    pub fn value(&self) -> Option<&Value> {
        match self {
            Self::Eq { value, .. }
            | Self::Neq { value, .. }
            | Self::Gt { value, .. }
            | Self::Gte { value, .. }
            | Self::Lt { value, .. }
            | Self::Lte { value, .. }
            | Self::In { value, .. }
            | Self::NotIn { value, .. } => Some(value),
            _ => None,
        }
    }

    /// The compared list for `in`/`notIn`.
    pub fn values(&self) -> Option<&[Value]> {
        match self {
            Self::In { value, .. } | Self::NotIn { value, .. } => {
                value.as_array().map(Vec::as_slice)
            }
            _ => None,
        }
    }

    /// Serializes this condition into its wire value.
    pub fn into_value(self) -> Value {
        serde_json::to_value(self).expect("Cond serialization is infallible")
    }
}

impl std::ops::Not for Cond {
    type Output = Cond;

    fn not(self) -> Cond {
        Cond::negate(self)
    }
}

impl fmt::Display for CmpOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Eq => "=",
            Self::Neq => "!=",
            Self::Gt => ">",
            Self::Gte => ">=",
            Self::Lt => "<",
            Self::Lte => "<=",
            Self::In => "in",
            Self::NotIn => "not in",
            Self::Empty => "empty",
            Self::NotEmpty => "not empty",
            Self::Truthy => "truthy",
        })
    }
}
