use serde_json::{Map, Number, Value};

use super::cond::Cond;
pub use crate::validation::pattern::{Pattern, PatternError};

/// Rust-idiomatic per-field validation rules that compile both to the wire
/// `constraints` map (for client UX) and to the server-side validation engine.
///
/// Rules stay typed from definition to evaluation: a Laravel rule string is parsed once,
/// when it is attached to a field ([`IntoRules`]), and a `regex:` pattern is compiled then.
/// A rule name the engine does not implement parses to [`Rule::Host`], which fails
/// closed at validation time unless the host registered a rule under that name.
#[derive(Debug, Clone, PartialEq)]
pub enum Rule {
    Required,
    Nullable,
    /// Skips every rule of the key when the key is absent from the input.
    Sometimes,
    /// Stops at the first failing rule of the key.
    Bail,
    Present,
    Filled,
    Accepted,
    String,
    Integer,
    Numeric,
    Boolean,
    Array,
    Email,
    Url,
    /// `url:http,https` — a URL whose scheme is one of these.
    UrlWith(Vec<String>),
    Min(f64),
    Max(f64),
    Between(f64, f64),
    Size(f64),
    Digits(usize),
    DigitsBetween(usize, usize),
    MultipleOf(f64),
    /// `gt:field` (or a numeric literal), compared by size like `min`/`max`.
    Gt(String),
    Gte(String),
    Lt(String),
    Lte(String),
    In(Vec<String>),
    NotIn(Vec<String>),
    Regex(Pattern),
    NotRegex(Pattern),
    Confirmed,
    Same(String),
    Different(String),
    Distinct {
        strict: bool,
        ignore_case: bool,
    },
    Date,
    After(String),
    Before(String),
    AfterOrEqual(String),
    BeforeOrEqual(String),
    Alpha,
    AlphaNum,
    AlphaDash,
    Uuid,
    Json,
    Lowercase,
    Uppercase,
    StartsWith(Vec<String>),
    EndsWith(Vec<String>),
    RequiredIf {
        field: String,
        values: Vec<String>,
    },
    RequiredUnless {
        field: String,
        values: Vec<String>,
    },
    RequiredWith(Vec<String>),
    RequiredWithout(Vec<String>),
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
    /// A rule the host implements (registered as a [`crate::validation::HostRule`]).
    /// Without a registration under `name`, validation fails closed with an internal error.
    Host {
        name: String,
        params: Vec<String>,
    },
    /// Escape hatch for any Laravel rule string (e.g. `"mimes:png,jpg"`); parsed into a
    /// typed rule when attached to a field, or at validation time otherwise.
    Raw(String),
}

/// A rule string that does not describe a valid rule (an authoring error).
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum RuleError {
    #[error("rule \"{rule}\": {reason}")]
    Malformed { rule: String, reason: &'static str },
    #[error(transparent)]
    Pattern(#[from] PatternError),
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

    /// Regex rule from a bare pattern (`r"^[a-z-]+$"`) or a PCRE literal (`"/^[a-z]+$/i"`).
    ///
    /// # Panics
    ///
    /// Panics when the pattern does not compile: an invalid pattern is an authoring error,
    /// never a passing check. Use [`Rule::try_regex`] to handle it instead.
    pub fn regex(pattern: impl Into<String>) -> Self {
        Self::try_regex(pattern).unwrap_or_else(|err| panic!("{err}"))
    }

    /// Fallible form of [`Rule::regex`].
    pub fn try_regex(pattern: impl Into<String>) -> Result<Self, PatternError> {
        Pattern::new(&delimited(pattern.into())).map(Self::Regex)
    }

    /// `not_regex` counterpart of [`Rule::regex`].
    ///
    /// # Panics
    ///
    /// Panics when the pattern does not compile.
    pub fn not_regex(pattern: impl Into<String>) -> Self {
        Pattern::new(&delimited(pattern.into()))
            .map(Self::NotRegex)
            .unwrap_or_else(|err| panic!("{err}"))
    }

    /// The Laravel rule name (`required_if`, `regex`, a host rule's own name, ...).
    pub fn name(&self) -> &str {
        match self {
            Self::Required => "required",
            Self::Nullable => "nullable",
            Self::Sometimes => "sometimes",
            Self::Bail => "bail",
            Self::Present => "present",
            Self::Filled => "filled",
            Self::Accepted => "accepted",
            Self::String => "string",
            Self::Integer => "integer",
            Self::Numeric => "numeric",
            Self::Boolean => "boolean",
            Self::Array => "array",
            Self::Email => "email",
            Self::Url | Self::UrlWith(_) => "url",
            Self::Min(_) => "min",
            Self::Max(_) => "max",
            Self::Between(..) => "between",
            Self::Size(_) => "size",
            Self::Digits(_) => "digits",
            Self::DigitsBetween(..) => "digits_between",
            Self::MultipleOf(_) => "multiple_of",
            Self::Gt(_) => "gt",
            Self::Gte(_) => "gte",
            Self::Lt(_) => "lt",
            Self::Lte(_) => "lte",
            Self::In(_) => "in",
            Self::NotIn(_) => "not_in",
            Self::Regex(_) => "regex",
            Self::NotRegex(_) => "not_regex",
            Self::Confirmed => "confirmed",
            Self::Same(_) => "same",
            Self::Different(_) => "different",
            Self::Distinct { .. } => "distinct",
            Self::Date => "date",
            Self::After(_) => "after",
            Self::Before(_) => "before",
            Self::AfterOrEqual(_) => "after_or_equal",
            Self::BeforeOrEqual(_) => "before_or_equal",
            Self::Alpha => "alpha",
            Self::AlphaNum => "alpha_num",
            Self::AlphaDash => "alpha_dash",
            Self::Uuid => "uuid",
            Self::Json => "json",
            Self::Lowercase => "lowercase",
            Self::Uppercase => "uppercase",
            Self::StartsWith(_) => "starts_with",
            Self::EndsWith(_) => "ends_with",
            Self::RequiredIf { .. } => "required_if",
            Self::RequiredUnless { .. } => "required_unless",
            Self::RequiredWith(_) => "required_with",
            Self::RequiredWithout(_) => "required_without",
            Self::RequiredIfAccepted(_) => "required_if_accepted",
            Self::Unique { .. } => "unique",
            Self::Exists { .. } => "exists",
            Self::Host { name, .. } => name,
            Self::Raw(raw) => parse_rule_pair(raw).0,
        }
    }

    /// The rule's parameters as Laravel would split them (used for messages and host rules).
    pub fn params(&self) -> Vec<String> {
        match self {
            Self::UrlWith(list)
            | Self::In(list)
            | Self::NotIn(list)
            | Self::StartsWith(list)
            | Self::EndsWith(list)
            | Self::RequiredWith(list)
            | Self::RequiredWithout(list) => list.clone(),
            Self::Min(n) | Self::Max(n) | Self::Size(n) | Self::MultipleOf(n) => {
                vec![format_num(*n)]
            }
            Self::Between(a, b) => vec![format_num(*a), format_num(*b)],
            Self::Digits(d) => vec![d.to_string()],
            Self::DigitsBetween(a, b) => vec![a.to_string(), b.to_string()],
            Self::Gt(p)
            | Self::Gte(p)
            | Self::Lt(p)
            | Self::Lte(p)
            | Self::Same(p)
            | Self::Different(p)
            | Self::After(p)
            | Self::Before(p)
            | Self::AfterOrEqual(p)
            | Self::BeforeOrEqual(p)
            | Self::RequiredIfAccepted(p) => vec![p.clone()],
            Self::Regex(p) | Self::NotRegex(p) => vec![p.source().to_string()],
            Self::Distinct {
                strict,
                ignore_case,
            } => [(*strict, "strict"), (*ignore_case, "ignore_case")]
                .into_iter()
                .filter(|(on, _)| *on)
                .map(|(_, name)| name.to_string())
                .collect(),
            Self::RequiredIf { field, values } | Self::RequiredUnless { field, values } => {
                std::iter::once(field.clone())
                    .chain(values.iter().cloned())
                    .collect()
            }
            Self::Unique {
                table,
                column,
                ignore,
            } => {
                let mut out = vec![table.clone(), column.clone()];
                out.extend(ignore.clone());
                out
            }
            Self::Exists { table, column } => vec![table.clone(), column.clone()],
            Self::Host { params, .. } => params.clone(),
            Self::Raw(raw) => match parse_rule_pair(raw) {
                (_, Some(arg)) => parse_csv(arg),
                (_, None) => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// Implicit rules run even when the key is absent or null (Laravel's `$implicitRules`).
    pub fn is_implicit(&self) -> bool {
        matches!(
            self,
            Self::Accepted
                | Self::Filled
                | Self::Present
                | Self::Required
                | Self::RequiredIf { .. }
                | Self::RequiredIfAccepted(_)
                | Self::RequiredUnless { .. }
                | Self::RequiredWith(_)
                | Self::RequiredWithout(_)
        )
    }

    /// Converts this typed rule into its canonical Laravel rule string (display only: a
    /// value holding a comma does not round-trip).
    pub fn to_rule_string(&self) -> String {
        if let Self::Raw(raw) = self {
            return raw.clone();
        }
        if let Self::Regex(p) | Self::NotRegex(p) = self {
            return format!("{}:{}", self.name(), p.source());
        }
        let params = self.params();
        if params.is_empty() && !matches!(self, Self::In(_) | Self::NotIn(_)) {
            self.name().to_string()
        } else {
            format!("{}:{}", self.name(), params.join(","))
        }
    }

    /// Parses a single Laravel rule string into a typed [`Rule`]. Unknown names become
    /// [`Rule::Host`].
    ///
    /// # Panics
    ///
    /// Panics on a malformed rule (`min:abc`, an invalid regex); see [`Rule::try_parse`].
    pub fn parse(rule: &str) -> Self {
        Self::try_parse(rule).unwrap_or_else(|err| panic!("{err}"))
    }

    /// Parses a single Laravel rule string, reporting malformed rules as [`RuleError`].
    pub fn try_parse(rule: &str) -> Result<Self, RuleError> {
        let (name, arg) = parse_rule_pair(rule.trim());
        let bad = |reason| RuleError::Malformed {
            rule: rule.to_string(),
            reason,
        };
        if let Some(simple) = valueless(name) {
            return match arg {
                None => Ok(simple),
                Some(_) => Err(bad("takes no parameters")),
            };
        }
        if matches!(name, "regex" | "not_regex") {
            let pattern = Pattern::new(arg.ok_or_else(|| bad("needs a pattern"))?)?;
            return Ok(if name == "regex" {
                Self::Regex(pattern)
            } else {
                Self::NotRegex(pattern)
            });
        }
        let params = arg.map(parse_csv).unwrap_or_default();
        parse_with_params(name, params).map_err(bad)
    }
}

impl From<&str> for Rule {
    fn from(raw: &str) -> Self {
        Self::Raw(raw.to_string())
    }
}

impl From<String> for Rule {
    fn from(raw: String) -> Self {
        Self::Raw(raw)
    }
}

fn valueless(name: &str) -> Option<Rule> {
    Some(match name {
        "required" => Rule::Required,
        "nullable" => Rule::Nullable,
        "sometimes" => Rule::Sometimes,
        "bail" => Rule::Bail,
        "present" => Rule::Present,
        "filled" => Rule::Filled,
        "accepted" => Rule::Accepted,
        "string" => Rule::String,
        "integer" => Rule::Integer,
        "numeric" => Rule::Numeric,
        "boolean" => Rule::Boolean,
        "array" => Rule::Array,
        "email" => Rule::Email,
        "confirmed" => Rule::Confirmed,
        "date" => Rule::Date,
        "alpha" => Rule::Alpha,
        "alpha_num" => Rule::AlphaNum,
        "alpha_dash" => Rule::AlphaDash,
        "uuid" => Rule::Uuid,
        "json" => Rule::Json,
        "lowercase" => Rule::Lowercase,
        "uppercase" => Rule::Uppercase,
        _ => return None,
    })
}

fn parse_with_params(name: &str, params: Vec<String>) -> Result<Rule, &'static str> {
    let one = |params: &[String]| match params {
        [p] if !p.is_empty() => Ok(p.clone()),
        _ => Err("needs exactly one parameter"),
    };
    let number = |params: &[String]| -> Result<f64, &'static str> {
        one(params)?.trim().parse().map_err(|_| "needs a number")
    };
    let count = |p: &String| -> Result<usize, &'static str> {
        p.trim().parse().map_err(|_| "needs a whole number")
    };
    Ok(match name {
        "url" if params.is_empty() => Rule::Url,
        "url" => Rule::UrlWith(params),
        "min" => Rule::Min(number(&params)?),
        "max" => Rule::Max(number(&params)?),
        "size" => Rule::Size(number(&params)?),
        "multiple_of" => Rule::MultipleOf(number(&params)?),
        "between" => match params.as_slice() {
            [a, b] => Rule::Between(
                a.trim().parse().map_err(|_| "needs two numbers")?,
                b.trim().parse().map_err(|_| "needs two numbers")?,
            ),
            _ => return Err("needs two numbers"),
        },
        "digits" => Rule::Digits(count(&one(&params)?)?),
        "digits_between" => match params.as_slice() {
            [a, b] => Rule::DigitsBetween(count(a)?, count(b)?),
            _ => return Err("needs two whole numbers"),
        },
        "gt" => Rule::Gt(one(&params)?),
        "gte" => Rule::Gte(one(&params)?),
        "lt" => Rule::Lt(one(&params)?),
        "lte" => Rule::Lte(one(&params)?),
        "in" => Rule::In(params),
        "not_in" => Rule::NotIn(params),
        "same" => Rule::Same(one(&params)?),
        "different" => Rule::Different(one(&params)?),
        "after" => Rule::After(one(&params)?),
        "before" => Rule::Before(one(&params)?),
        "after_or_equal" => Rule::AfterOrEqual(one(&params)?),
        "before_or_equal" => Rule::BeforeOrEqual(one(&params)?),
        "starts_with" => Rule::StartsWith(params),
        "ends_with" => Rule::EndsWith(params),
        "distinct" => {
            if params.iter().any(|p| p != "strict" && p != "ignore_case") {
                return Err("accepts only strict and ignore_case");
            }
            Rule::Distinct {
                strict: params.iter().any(|p| p == "strict"),
                ignore_case: params.iter().any(|p| p == "ignore_case"),
            }
        }
        "required_if" | "required_unless" => {
            let mut it = params.into_iter();
            let field = it.next().filter(|f| !f.is_empty());
            let values: Vec<String> = it.collect();
            let (Some(field), false) = (field, values.is_empty()) else {
                return Err("needs a field and at least one value");
            };
            if name == "required_if" {
                Rule::RequiredIf { field, values }
            } else {
                Rule::RequiredUnless { field, values }
            }
        }
        "required_with" | "required_without" => {
            if params.is_empty() || params.iter().any(String::is_empty) {
                return Err("needs at least one field");
            }
            if name == "required_with" {
                Rule::RequiredWith(params)
            } else {
                Rule::RequiredWithout(params)
            }
        }
        "required_if_accepted" => Rule::RequiredIfAccepted(one(&params)?),
        "unique" => match params.as_slice() {
            [table, column, rest @ ..] if !table.is_empty() && !column.is_empty() => Rule::Unique {
                table: table.clone(),
                column: column.clone(),
                ignore: rest
                    .first()
                    .filter(|id| !id.is_empty() && !id.eq_ignore_ascii_case("null"))
                    .cloned(),
            },
            _ => return Err("needs table,column[,ignore]"),
        },
        "exists" => match params.as_slice() {
            [table, column] if !table.is_empty() && !column.is_empty() => Rule::Exists {
                table: table.clone(),
                column: column.clone(),
            },
            _ => return Err("needs table,column"),
        },
        "" => return Err("has no name"),
        other => Rule::Host {
            name: other.to_string(),
            params,
        },
    })
}

fn delimited(pattern: String) -> String {
    let mut chars = pattern.chars();
    let wrapped = matches!(
        (chars.next(), pattern.rfind('/')),
        (Some('/'), Some(end)) if end > 0
    );
    if wrapped {
        pattern
    } else {
        format!("/{pattern}/")
    }
}

fn format_num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        n.to_string()
    }
}

/// Converts typed [`Rule`]s, arrays of rules, or pipe-delimited Laravel rule strings into
/// typed rules, parsing every string once.
pub trait IntoRules {
    /// # Panics
    ///
    /// Panics on a malformed rule string; `owner` names the field in the message.
    fn into_rules(self, owner: &str) -> Vec<Rule>;
}

/// Former name of [`IntoRules`].
pub use self::IntoRules as IntoRuleStrings;

fn resolved(rule: Rule, owner: &str) -> Rule {
    match rule {
        Rule::Raw(raw) => Rule::try_parse(&raw).unwrap_or_else(|err| panic!("\"{owner}\": {err}")),
        typed => typed,
    }
}

impl IntoRules for Rule {
    fn into_rules(self, owner: &str) -> Vec<Rule> {
        vec![resolved(self, owner)]
    }
}

impl IntoRules for Vec<Rule> {
    fn into_rules(self, owner: &str) -> Vec<Rule> {
        self.into_iter().map(|r| resolved(r, owner)).collect()
    }
}

impl<const N: usize> IntoRules for [Rule; N] {
    fn into_rules(self, owner: &str) -> Vec<Rule> {
        self.into_iter().map(|r| resolved(r, owner)).collect()
    }
}

impl IntoRules for &str {
    fn into_rules(self, owner: &str) -> Vec<Rule> {
        if self.contains("regex:") {
            panic!(
                "\"{owner}\": pass regex rules as an array or Rule::regex - '|' inside the pattern would be split."
            );
        }
        self.split('|')
            .filter(|s| !s.is_empty())
            .map(|s| resolved(Rule::Raw(s.to_string()), owner))
            .collect()
    }
}

impl IntoRules for String {
    fn into_rules(self, owner: &str) -> Vec<Rule> {
        self.as_str().into_rules(owner)
    }
}

impl IntoRules for Vec<String> {
    fn into_rules(self, owner: &str) -> Vec<Rule> {
        self.into_iter()
            .map(|s| resolved(Rule::Raw(s), owner))
            .collect()
    }
}

impl<const N: usize> IntoRules for [&str; N] {
    fn into_rules(self, owner: &str) -> Vec<Rule> {
        self.into_iter()
            .map(|s| resolved(Rule::Raw(s.to_string()), owner))
            .collect()
    }
}

/// Appends rules not already present while preserving order.
pub fn append_rules(existing: &mut Vec<Rule>, incoming: Vec<Rule>) {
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

/// Converts rules into the wire `constraints` map (`required`, `email`, `url`, `integer`,
/// `min`, `max`, `regex`, `in`); every other rule is server-only.
pub fn to_constraints(rules: &[Rule]) -> Map<String, Value> {
    let mut out = Map::new();
    for rule in rules {
        let parsed;
        let rule = match rule {
            Rule::Raw(raw) => match Rule::try_parse(raw) {
                Ok(typed) => {
                    parsed = typed;
                    &parsed
                }
                Err(_) => continue,
            },
            typed => typed,
        };
        match rule {
            Rule::Required | Rule::Email | Rule::Url | Rule::UrlWith(_) | Rule::Integer => {
                out.insert(rule.name().into(), Value::Bool(true));
            }
            Rule::Min(n) | Rule::Max(n) => {
                out.insert(rule.name().into(), num_value(*n));
            }
            Rule::In(values) => {
                out.insert(
                    "in".into(),
                    Value::Array(values.iter().cloned().map(Value::String).collect()),
                );
            }
            Rule::Regex(pattern) => {
                out.insert("regex".into(), Value::String(pattern.bare().to_string()));
            }
            _ => {}
        }
    }
    out
}

fn num_value(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        Value::Number((n as i64).into())
    } else {
        Number::from_f64(n)
            .map(Value::Number)
            .unwrap_or_else(|| Value::String(n.to_string()))
    }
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
            let mut val = Vec::new();
            let mut i = at + 1;
            while i < bytes.len() {
                if bytes[i] == b'"' {
                    if i + 1 < bytes.len() && bytes[i + 1] == b'"' {
                        val.push(b'"');
                        i += 2;
                    } else {
                        i += 1;
                        break;
                    }
                } else {
                    val.push(bytes[i]);
                    i += 1;
                }
            }
            out.push(String::from_utf8_lossy(&val).into_owned());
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
///
/// # Panics
///
/// Panics for an operator that has no server-side equivalent.
pub fn cond_to_required_rule(cond: &Cond) -> Rule {
    let field = cond.field().unwrap_or("").to_string();
    match cond {
        Cond::Eq { value, .. } => Rule::RequiredIf {
            field,
            values: rule_list(
                value
                    .as_array()
                    .map_or(std::slice::from_ref(value), Vec::as_slice),
            ),
        },
        Cond::In { value, .. } => Rule::RequiredIf {
            field,
            values: rule_list(value),
        },
        Cond::Neq { value, .. } => Rule::RequiredUnless {
            field,
            values: rule_list(
                value
                    .as_array()
                    .map_or(std::slice::from_ref(value), Vec::as_slice),
            ),
        },
        Cond::NotIn { value, .. } => Rule::RequiredUnless {
            field,
            values: rule_list(value),
        },
        Cond::NotEmpty { .. } => Rule::RequiredWith(vec![field]),
        Cond::Truthy { .. } => Rule::RequiredIfAccepted(field),
        Cond::Empty { .. } => Rule::RequiredWithout(vec![field]),
        other => panic!(
            "requiredIf: operator \"{}\" is not supported server-side",
            other.op().unwrap_or("")
        ),
    }
}

fn rule_value(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn rule_list(values: &[Value]) -> Vec<String> {
    values.iter().map(rule_value).collect()
}
