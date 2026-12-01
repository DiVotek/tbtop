use serde_json::{Map, Number, Value};

use super::cond::Cond;

/// Rust-idiomatic per-field validation rules that compile both to the wire
/// `constraints` map (for client UX) and to the server-side validation engine.
#[derive(Debug, Clone, PartialEq)]
pub enum Rule {
    Required,
    Nullable,
    String,
    Integer,
    Numeric,
    Boolean,
    Array,
    Email,
    Url,
    Min(f64),
    Max(f64),
    Between(f64, f64),
    Digits(usize),
    In(Vec<String>),
    NotIn(Vec<String>),
    Regex(String),
    Confirmed,
    Same(String),
    Different(String),
    Date,
    After(String),
    Before(String),
    Alpha,
    AlphaNum,
    Uuid,
    Json,
    RequiredIf {
        field: String,
        values: Vec<String>,
    },
    RequiredUnless {
        field: String,
        values: Vec<String>,
    },
    RequiredWith(String),
    RequiredWithout(String),
    RequiredIfAccepted(String),
    Unique {
        table: String,
        column: String,
        ignore: Option<String>,
    },
    Exists {
        table: String,
        column: String,
    },
    /// Escape hatch for any Laravel rule string (e.g. `"mimes:png,jpg"`).
    Raw(String),
}

impl Rule {
    /// Ergonomic constructor accepting any integer or float (`Rule::min(3)`).
    pub fn min(n: impl Into<f64>) -> Self {
        Self::Min(n.into())
    }

    /// Ergonomic constructor accepting any integer or float (`Rule::max(200)`).
    pub fn max(n: impl Into<f64>) -> Self {
        Self::Max(n.into())
    }

    /// Ergonomic constructor accepting any integer or float bounds (`Rule::between(1, 100)`).
    pub fn between(a: impl Into<f64>, b: impl Into<f64>) -> Self {
        Self::Between(a.into(), b.into())
    }

    /// Ergonomic constructor for `in:...` (`Rule::is_in(["draft", "published"])`).
    pub fn is_in(vals: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::In(vals.into_iter().map(Into::into).collect())
    }

    /// Ergonomic constructor for `not_in:...` (`Rule::not_in(["archived"])`).
    pub fn not_in(vals: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::NotIn(vals.into_iter().map(Into::into).collect())
    }

    /// Ergonomic regex rule; automatically wraps bare patterns (`r"^[a-z-]+$"`) in `/.../` for Laravel wire compatibility.
    pub fn regex(pattern: impl Into<String>) -> Self {
        let pat = pattern.into();
        if pat.len() >= 2 && pat.starts_with('/') && pat.ends_with('/') {
            Self::Regex(pat)
        } else {
            Self::Regex(format!("/{pat}/"))
        }
    }

    /// Converts this typed rule into its canonical Laravel rule string.
    pub fn to_rule_string(&self) -> String {
        match self {
            Self::Required => "required".into(),
            Self::Nullable => "nullable".into(),
            Self::String => "string".into(),
            Self::Integer => "integer".into(),
            Self::Numeric => "numeric".into(),
            Self::Boolean => "boolean".into(),
            Self::Array => "array".into(),
            Self::Email => "email".into(),
            Self::Url => "url".into(),
            Self::Min(n) => format!("min:{}", format_num(*n)),
            Self::Max(n) => format!("max:{}", format_num(*n)),
            Self::Between(a, b) => format!("between:{},{}", format_num(*a), format_num(*b)),
            Self::Digits(d) => format!("digits:{d}"),
            Self::In(vals) => format!("in:{}", vals.join(",")),
            Self::NotIn(vals) => format!("not_in:{}", vals.join(",")),
            Self::Regex(pat) => format!("regex:{pat}"),
            Self::Confirmed => "confirmed".into(),
            Self::Same(f) => format!("same:{f}"),
            Self::Different(f) => format!("different:{f}"),
            Self::Date => "date".into(),
            Self::After(d) => format!("after:{d}"),
            Self::Before(d) => format!("before:{d}"),
            Self::Alpha => "alpha".into(),
            Self::AlphaNum => "alpha_num".into(),
            Self::Uuid => "uuid".into(),
            Self::Json => "json".into(),
            Self::RequiredIf { field, values } => {
                format!("required_if:{field},{}", values.join(","))
            }
            Self::RequiredUnless { field, values } => {
                format!("required_unless:{field},{}", values.join(","))
            }
            Self::RequiredWith(f) => format!("required_with:{f}"),
            Self::RequiredWithout(f) => format!("required_without:{f}"),
            Self::RequiredIfAccepted(f) => format!("required_if_accepted:{f}"),
            Self::Unique {
                table,
                column,
                ignore,
            } => match ignore {
                Some(id) => format!("unique:{table},{column},{id}"),
                None => format!("unique:{table},{column}"),
            },
            Self::Exists { table, column } => format!("exists:{table},{column}"),
            Self::Raw(s) => s.clone(),
        }
    }

    /// Parses a single Laravel rule string into a [`Rule`].
    pub fn parse(rule: &str) -> Self {
        let (name, arg) = parse_rule_pair(rule);
        match (name, arg) {
            ("required", None) => Self::Required,
            ("nullable", None) => Self::Nullable,
            ("string", None) => Self::String,
            ("integer", None) => Self::Integer,
            ("numeric", None) => Self::Numeric,
            ("boolean", None) => Self::Boolean,
            ("array", None) => Self::Array,
            ("email", None) => Self::Email,
            ("url", None) => Self::Url,
            ("min", Some(v)) => v
                .parse::<f64>()
                .map(Self::Min)
                .unwrap_or_else(|_| Self::Raw(rule.into())),
            ("max", Some(v)) => v
                .parse::<f64>()
                .map(Self::Max)
                .unwrap_or_else(|_| Self::Raw(rule.into())),
            ("digits", Some(v)) => v
                .parse::<usize>()
                .map(Self::Digits)
                .unwrap_or_else(|_| Self::Raw(rule.into())),
            ("in", Some(v)) => Self::In(parse_csv(v)),
            ("not_in", Some(v)) => Self::NotIn(parse_csv(v)),
            ("regex", Some(v)) => Self::Regex(v.into()),
            ("confirmed", None) => Self::Confirmed,
            ("same", Some(v)) => Self::Same(v.into()),
            ("different", Some(v)) => Self::Different(v.into()),
            ("date", None) => Self::Date,
            ("after", Some(v)) => Self::After(v.into()),
            ("before", Some(v)) => Self::Before(v.into()),
            ("alpha", None) => Self::Alpha,
            ("alpha_num", None) => Self::AlphaNum,
            ("uuid", None) => Self::Uuid,
            ("json", None) => Self::Json,
            _ => Self::Raw(rule.into()),
        }
    }
}

fn format_num(n: f64) -> String {
    if n.fract() == 0.0 {
        format!("{}", n as i64)
    } else {
        n.to_string()
    }
}

/// Converts typed [`Rule`]s, arrays of rules, or pipe-delimited Laravel rule strings into a `Vec<String>`.
pub trait IntoRuleStrings {
    fn into_rule_strings(self, owner: &str) -> Vec<String>;
}

impl IntoRuleStrings for Rule {
    fn into_rule_strings(self, _owner: &str) -> Vec<String> {
        vec![self.to_rule_string()]
    }
}

impl IntoRuleStrings for Vec<Rule> {
    fn into_rule_strings(self, _owner: &str) -> Vec<String> {
        self.into_iter().map(|r| r.to_rule_string()).collect()
    }
}

impl<const N: usize> IntoRuleStrings for [Rule; N] {
    fn into_rule_strings(self, _owner: &str) -> Vec<String> {
        self.into_iter().map(|r| r.to_rule_string()).collect()
    }
}

impl IntoRuleStrings for &str {
    fn into_rule_strings(self, owner: &str) -> Vec<String> {
        if self.contains("regex:") {
            panic!(
                "\"{owner}\": pass regex rules as an array or Rule::Regex - '|' inside the pattern would be split."
            );
        }
        self.split('|')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    }
}

impl IntoRuleStrings for String {
    fn into_rule_strings(self, owner: &str) -> Vec<String> {
        self.as_str().into_rule_strings(owner)
    }
}

impl IntoRuleStrings for Vec<String> {
    fn into_rule_strings(self, _owner: &str) -> Vec<String> {
        self
    }
}

impl<const N: usize> IntoRuleStrings for [&str; N] {
    fn into_rule_strings(self, _owner: &str) -> Vec<String> {
        self.into_iter().map(String::from).collect()
    }
}

/// Appends unique rule strings while preserving order.
pub fn append_rules(existing: &mut Vec<String>, incoming: Vec<String>) {
    for rule in incoming {
        if !existing.contains(&rule) {
            existing.push(rule);
        }
    }
}

/// Splits `"name:arg"` into `("name", Some("arg"))`.
pub fn parse_rule_pair(rule: &str) -> (&str, Option<&str>) {
    match rule.find(':') {
        Some(idx) => (&rule[..idx], Some(&rule[idx + 1..])),
        None => (rule, None),
    }
}

/// Converts rule strings into the wire `constraints` map (`required`, `email`, `url`, `integer`, `min`, `max`, `regex`, `in`).
pub fn to_constraints(rules: &[String]) -> Map<String, Value> {
    let mut out = Map::new();
    for rule in rules {
        let (name, value) = parse_rule_pair(rule);
        match (name, value) {
            ("required" | "email" | "url" | "integer", _) => {
                out.insert(name.into(), Value::Bool(true));
            }
            ("min" | "max", Some(v)) => {
                let val = if let Ok(i) = v.trim().parse::<i64>() {
                    Value::Number(i.into())
                } else if let Ok(f) = v.trim().parse::<f64>() {
                    Number::from_f64(f)
                        .map(Value::Number)
                        .unwrap_or_else(|| Value::String(v.into()))
                } else {
                    Value::String(v.into())
                };
                out.insert(name.into(), val);
            }
            ("in", Some(v)) => {
                out.insert(
                    "in".into(),
                    Value::Array(parse_csv(v).into_iter().map(Value::String).collect()),
                );
            }
            ("regex", Some(v)) => {
                out.insert("regex".into(), Value::String(bare_pattern(v)));
            }
            _ => {}
        }
    }
    out
}

/// Strips PCRE delimiters (`/pat/i` -> `pat`) for client `new RegExp`.
pub fn bare_pattern(value: &str) -> String {
    let mut chars = value.chars();
    let Some(delim) = chars.next() else {
        return String::new();
    };
    if let Some(end) = value.rfind(delim)
        && end >= delim.len_utf8()
    {
        return value[delim.len_utf8()..end].to_string();
    }
    value.to_string()
}

/// Single-line CSV parser matching PHP `str_getcsv`.
pub fn parse_csv(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut at = 0;
    while at <= bytes.len() {
        if at < bytes.len() && bytes[at] == b'"' {
            let mut val = String::new();
            let mut i = at + 1;
            while i < bytes.len() {
                if bytes[i] == b'"' {
                    if i + 1 < bytes.len() && bytes[i + 1] == b'"' {
                        val.push('"');
                        i += 2;
                    } else {
                        i += 1;
                        break;
                    }
                } else {
                    val.push(bytes[i] as char);
                    i += 1;
                }
            }
            out.push(val);
            if let Some(comma) = line[i..].find(',') {
                at = i + comma + 1;
            } else {
                break;
            }
        } else if let Some(comma) = line[at..].find(',') {
            out.push(line[at..at + comma].to_string());
            at = at + comma + 1;
        } else {
            out.push(line[at..].to_string());
            break;
        }
    }
    out
}

/// Converts a field-comparison [`Cond`] into its server-side `required_*` rule.
pub fn cond_to_required_rule(cond: &Cond) -> String {
    let op = cond.op().unwrap_or("");
    let field = cond.field().unwrap_or("");
    match op {
        "eq" => format!("required_if:{field},{}", rule_value(cond.value())),
        "in" => format!("required_if:{field},{}", rule_list(cond.value())),
        "neq" => format!("required_unless:{field},{}", rule_value(cond.value())),
        "notIn" => format!("required_unless:{field},{}", rule_list(cond.value())),
        "notEmpty" => format!("required_with:{field}"),
        "truthy" => format!("required_if_accepted:{field}"),
        "empty" => format!("required_without:{field}"),
        other => panic!("requiredIf: operator \"{other}\" is not supported server-side"),
    }
}

fn rule_value(value: Option<&Value>) -> String {
    let text = match value {
        None | Some(Value::Null) => "null".to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    };
    assert!(
        !text.contains(','),
        "requiredIf: value \"{text}\" contains a comma, which cannot be encoded in a Laravel rule string"
    );
    text
}

fn rule_list(value: Option<&Value>) -> String {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| rule_value(Some(v)))
            .collect::<Vec<_>>()
            .join(","),
        other => rule_value(other),
    }
}
