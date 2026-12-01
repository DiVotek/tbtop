use serde_json::{Map, Value};

/// Serializable condition AST node matching `structure.schema.json#/$defs/condition`.
#[derive(Debug, Clone, PartialEq)]
pub struct Cond(Map<String, Value>);

impl Cond {
    fn binary(op: &str, field: impl Into<String>, value: Value) -> Self {
        let mut m = Map::new();
        m.insert("op".into(), Value::String(op.into()));
        m.insert("field".into(), Value::String(field.into()));
        m.insert("value".into(), value);
        Self(m)
    }

    fn unary(op: &str, field: impl Into<String>) -> Self {
        let mut m = Map::new();
        m.insert("op".into(), Value::String(op.into()));
        m.insert("field".into(), Value::String(field.into()));
        Self(m)
    }

    pub fn eq(field: impl Into<String>, value: impl Into<Value>) -> Self {
        Self::binary("eq", field, value.into())
    }

    pub fn neq(field: impl Into<String>, value: impl Into<Value>) -> Self {
        Self::binary("neq", field, value.into())
    }

    pub fn gt(field: impl Into<String>, value: impl Into<Value>) -> Self {
        Self::binary("gt", field, value.into())
    }

    pub fn gte(field: impl Into<String>, value: impl Into<Value>) -> Self {
        Self::binary("gte", field, value.into())
    }

    pub fn lt(field: impl Into<String>, value: impl Into<Value>) -> Self {
        Self::binary("lt", field, value.into())
    }

    pub fn lte(field: impl Into<String>, value: impl Into<Value>) -> Self {
        Self::binary("lte", field, value.into())
    }

    pub fn is_in(field: impl Into<String>, values: Vec<Value>) -> Self {
        Self::binary("in", field, Value::Array(values))
    }

    pub fn not_in(field: impl Into<String>, values: Vec<Value>) -> Self {
        Self::binary("notIn", field, Value::Array(values))
    }

    pub fn empty(field: impl Into<String>) -> Self {
        Self::unary("empty", field)
    }

    pub fn not_empty(field: impl Into<String>) -> Self {
        Self::unary("notEmpty", field)
    }

    pub fn truthy(field: impl Into<String>) -> Self {
        Self::unary("truthy", field)
    }

    pub fn all(conds: impl IntoIterator<Item = Cond>) -> Self {
        let mut m = Map::new();
        m.insert("op".into(), Value::String("all".into()));
        m.insert(
            "conds".into(),
            Value::Array(conds.into_iter().map(Cond::to_value).collect()),
        );
        Self(m)
    }

    pub fn any(conds: impl IntoIterator<Item = Cond>) -> Self {
        let mut m = Map::new();
        m.insert("op".into(), Value::String("any".into()));
        m.insert(
            "conds".into(),
            Value::Array(conds.into_iter().map(Cond::to_value).collect()),
        );
        Self(m)
    }

    pub fn negate(cond: Cond) -> Self {
        let mut m = Map::new();
        m.insert("op".into(), Value::String("not".into()));
        m.insert("cond".into(), cond.to_value());
        Self(m)
    }

    pub fn server() -> Self {
        let mut m = Map::new();
        m.insert("op".into(), Value::String("server".into()));
        Self(m)
    }

    /// Shorthand matching PHP/TS: `=`, `!=`, `>`, `>=`, `<`, `<=`, `in`, `not in`, `empty`, `not empty`, `truthy`.
    pub fn shorthand(field: impl Into<String>, op: &str, value: impl Into<Value>) -> Self {
        let v = value.into();
        match op {
            "=" => Self::eq(field, v),
            "!=" => Self::neq(field, v),
            ">" => Self::gt(field, v),
            ">=" => Self::gte(field, v),
            "<" => Self::lt(field, v),
            "<=" => Self::lte(field, v),
            "in" => {
                let list = match v {
                    Value::Array(a) => a,
                    Value::Null => vec![],
                    other => vec![other],
                };
                Self::is_in(field, list)
            }
            "not in" => {
                let list = match v {
                    Value::Array(a) => a,
                    Value::Null => vec![],
                    other => vec![other],
                };
                Self::not_in(field, list)
            }
            "empty" => Self::empty(field),
            "not empty" => Self::not_empty(field),
            "truthy" => Self::truthy(field),
            other => panic!("Unknown condition operator \"{other}\"."),
        }
    }

    pub fn op(&self) -> Option<&str> {
        self.0.get("op").and_then(Value::as_str)
    }

    pub fn field(&self) -> Option<&str> {
        self.0.get("field").and_then(Value::as_str)
    }

    pub fn value(&self) -> Option<&Value> {
        self.0.get("value")
    }

    pub fn to_value(self) -> Value {
        Value::Object(self.0)
    }

    pub fn as_map(&self) -> &Map<String, Value> {
        &self.0
    }
}
