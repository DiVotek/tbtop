//! PCRE-style `regex:` patterns, compiled once when the rule is defined.
//!
//! Laravel's `regex:/pattern/flags` is a PCRE literal: a delimiter, the body, the closing
//! delimiter, then modifiers. [`Pattern`] translates that literal into a [`fancy_regex::Regex`]
//! (which, unlike the `regex` crate, supports lookaround and backreferences) with the PCRE
//! modifiers mapped onto inline flags. A literal that does not compile is an authoring error
//! ([`PatternError`]) and never a passing check.

use std::fmt;
use std::sync::Arc;

/// Why a `regex:` literal could not be compiled.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PatternError {
    #[error("regex \"{0}\" is empty")]
    Empty(String),
    #[error("regex \"{0}\": the delimiter must not be alphanumeric, a backslash or whitespace")]
    Delimiter(String),
    #[error("regex \"{0}\" has no closing delimiter")]
    Unterminated(String),
    #[error("regex \"{pattern}\": modifier '{modifier}' is not supported")]
    Modifier { pattern: String, modifier: char },
    #[error("regex \"{pattern}\" does not compile: {reason}")]
    Syntax { pattern: String, reason: String },
}

/// A compiled PCRE literal (`/^[a-z]+$/i`). Equality compares the literal as written.
#[derive(Clone)]
pub struct Pattern {
    source: String,
    body: String,
    regex: Arc<fancy_regex::Regex>,
}

impl Pattern {
    /// Compiles a delimited PCRE literal such as `/^\d+$/` or `#^a/b$#i`.
    ///
    /// Supported modifiers: `i`, `m`, `s`, `x`, `U` (mapped to inline flags), and `u`, `D`
    /// (no-ops: patterns are Unicode-aware and `$` already matches only at the very end).
    pub fn new(literal: &str) -> Result<Self, PatternError> {
        let (body, modifiers) = split_literal(literal)?;
        let mut flags = String::new();
        for modifier in modifiers.chars() {
            match modifier {
                'i' | 'm' | 's' | 'x' | 'U' => flags.push(modifier),
                'u' | 'D' => {}
                other => {
                    return Err(PatternError::Modifier {
                        pattern: literal.to_string(),
                        modifier: other,
                    });
                }
            }
        }
        let compiled = if flags.is_empty() {
            body.to_string()
        } else {
            format!("(?{flags}){body}")
        };
        let regex = fancy_regex::Regex::new(&compiled).map_err(|err| PatternError::Syntax {
            pattern: literal.to_string(),
            reason: err.to_string(),
        })?;
        Ok(Self {
            source: literal.to_string(),
            body: body.to_string(),
            regex: Arc::new(regex),
        })
    }

    /// The literal as written, delimiters and modifiers included.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The body without delimiters or modifiers (what the client feeds to `new RegExp`).
    pub fn bare(&self) -> &str {
        &self.body
    }

    /// Whether the pattern matches anywhere in `text`.
    ///
    /// # Errors
    ///
    /// Fails when matching exceeds the backtracking limit; callers must treat that as an
    /// internal error, not as a pass.
    pub fn is_match(&self, text: &str) -> Result<bool, Box<fancy_regex::Error>> {
        self.regex.is_match(text).map_err(Box::new)
    }
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source
    }
}

impl fmt::Debug for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Pattern").field(&self.source).finish()
    }
}

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.source)
    }
}

/// Splits `/body/flags` into `(body, flags)`; bracket delimiters close with their pair.
fn split_literal(literal: &str) -> Result<(&str, &str), PatternError> {
    let Some(open) = literal.chars().next() else {
        return Err(PatternError::Empty(literal.to_string()));
    };
    if open.is_alphanumeric() || open == '\\' || open.is_whitespace() {
        return Err(PatternError::Delimiter(literal.to_string()));
    }
    let close = match open {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '<' => '>',
        other => other,
    };
    let start = open.len_utf8();
    match literal.rfind(close) {
        Some(end) if end >= start => Ok((&literal[start..end], &literal[end + close.len_utf8()..])),
        _ => Err(PatternError::Unterminated(literal.to_string())),
    }
}
