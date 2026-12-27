//! Laravel rule strings into typed [`Rule`]s: names, parameters, regex delimiters and CSV
//! lists.

use super::Rule;

pub(super) fn valueless(name: &str) -> Option<Rule> {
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

pub(super) fn parse_with_params(name: &str, params: Vec<String>) -> Result<Rule, &'static str> {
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
        "decimal" => match params.as_slice() {
            [a] => Rule::Decimal(count(a)?, None),
            [a, b] => Rule::Decimal(count(a)?, Some(count(b)?)),
            _ => return Err("needs one or two whole numbers"),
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
        "daterange_order" => Rule::DaterangeOrder,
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

pub(super) fn delimited(pattern: String) -> String {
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

pub(super) fn format_num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        n.to_string()
    }
}

/// Splits `"name:arg"` into `("name", Some("arg"))`.
pub fn parse_rule_pair(rule: &str) -> (&str, Option<&str>) {
    match rule.find(':') {
        Some(idx) => (&rule[..idx], Some(&rule[idx + 1..])),
        None => (rule, None),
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
