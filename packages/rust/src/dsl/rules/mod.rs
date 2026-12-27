//! Per-field validation rules ([`Rule`]): typed from the DSL to the validation engine.

pub use crate::validation::pattern::{Pattern, PatternError};

mod constraints;
mod into;
mod parse;

pub use constraints::{cond_to_required_rule, to_constraints};
pub use into::{IntoRuleStrings, IntoRules, append_rules};
pub use parse::{bare_pattern, parse_csv, parse_rule_pair};
use parse::{delimited, format_num, parse_with_params, valueless};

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
    /// `decimal:min[,max]` — the digits after the point, as written: exactly `min`, or
    /// `min` to `max`.
    Decimal(usize, Option<usize>),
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
    /// A daterange's `to` may not come before its `from`; an open end passes. The
    /// rule walker adds it to every daterange (DaterangeOrder.php).
    DaterangeOrder,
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
            Self::Decimal(..) => "decimal",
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
            Self::DaterangeOrder => "daterange_order",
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
            Self::Decimal(a, None) => vec![a.to_string()],
            Self::Decimal(a, Some(b)) => vec![a.to_string(), b.to_string()],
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
