//! Laravel's `lang/en/validation.php`, for the rules the validator implements.

/// Which family of a size rule's message applies (`min.string` vs `min.numeric`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeKind {
    Numeric,
    Array,
    String,
}

impl SizeKind {
    fn suffix(self) -> &'static str {
        match self {
            Self::Numeric => "numeric",
            Self::Array => "array",
            Self::String => "string",
        }
    }
}

/// The default message template of a rule, picking the size family when it has one.
pub fn template(name: &str, kind: SizeKind) -> Option<&'static str> {
    sized(name, kind).or_else(|| plain(name))
}

fn sized(name: &str, kind: SizeKind) -> Option<&'static str> {
    Some(match (name, kind.suffix()) {
        ("between", "array") => "The :attribute field must have between :min and :max items.",
        ("between", "numeric") => "The :attribute field must be between :min and :max.",
        ("between", _) => "The :attribute field must be between :min and :max characters.",
        ("max", "array") => "The :attribute field must not have more than :max items.",
        ("max", "numeric") => "The :attribute field must not be greater than :max.",
        ("max", _) => "The :attribute field must not be greater than :max characters.",
        ("min", "array") => "The :attribute field must have at least :min items.",
        ("min", "numeric") => "The :attribute field must be at least :min.",
        ("min", _) => "The :attribute field must be at least :min characters.",
        ("size", "array") => "The :attribute field must contain :size items.",
        ("size", "numeric") => "The :attribute field must be :size.",
        ("size", _) => "The :attribute field must be :size characters.",
        ("gt", "array") => "The :attribute field must have more than :value items.",
        ("gt", "numeric") => "The :attribute field must be greater than :value.",
        ("gt", _) => "The :attribute field must be greater than :value characters.",
        ("gte", "array") => "The :attribute field must have :value items or more.",
        ("gte", "numeric") => "The :attribute field must be greater than or equal to :value.",
        ("gte", _) => "The :attribute field must be greater than or equal to :value characters.",
        ("lt", "array") => "The :attribute field must have less than :value items.",
        ("lt", "numeric") => "The :attribute field must be less than :value.",
        ("lt", _) => "The :attribute field must be less than :value characters.",
        ("lte", "array") => "The :attribute field must not have more than :value items.",
        ("lte", "numeric") => "The :attribute field must be less than or equal to :value.",
        ("lte", _) => "The :attribute field must be less than or equal to :value characters.",
        _ => return None,
    })
}

fn plain(name: &str) -> Option<&'static str> {
    Some(match name {
        "accepted" => "The :attribute field must be accepted.",
        "after" => "The :attribute field must be a date after :date.",
        "after_or_equal" => "The :attribute field must be a date after or equal to :date.",
        "alpha" => "The :attribute field must only contain letters.",
        "alpha_dash" => {
            "The :attribute field must only contain letters, numbers, dashes, and underscores."
        }
        "alpha_num" => "The :attribute field must only contain letters and numbers.",
        "array" => "The :attribute field must be an array.",
        "before" => "The :attribute field must be a date before :date.",
        "before_or_equal" => "The :attribute field must be a date before or equal to :date.",
        "boolean" => "The :attribute field must be true or false.",
        "confirmed" => "The :attribute field confirmation does not match.",
        "date" => "The :attribute field must be a valid date.",
        "different" => "The :attribute field and :other must be different.",
        "digits" => "The :attribute field must be :digits digits.",
        "digits_between" => "The :attribute field must be between :min and :max digits.",
        "distinct" => "The :attribute field has a duplicate value.",
        "email" => "The :attribute field must be a valid email address.",
        "ends_with" => "The :attribute field must end with one of the following: :values.",
        "exists" | "in" | "not_in" => "The selected :attribute is invalid.",
        "filled" => "The :attribute field must have a value.",
        "integer" => "The :attribute field must be an integer.",
        "json" => "The :attribute field must be a valid JSON string.",
        "lowercase" => "The :attribute field must be lowercase.",
        "multiple_of" => "The :attribute field must be a multiple of :value.",
        "decimal" => "The :attribute field must have :decimal decimal places.",
        "not_regex" | "regex" => "The :attribute field format is invalid.",
        "numeric" => "The :attribute field must be a number.",
        "present" => "The :attribute field must be present.",
        "required" => "The :attribute field is required.",
        "required_if" => "The :attribute field is required when :other is :value.",
        "required_if_accepted" => "The :attribute field is required when :other is accepted.",
        "required_unless" => "The :attribute field is required unless :other is in :values.",
        "required_with" => "The :attribute field is required when :values is present.",
        "required_without" => "The :attribute field is required when :values is not present.",
        "same" => "The :attribute field must match :other.",
        "starts_with" => "The :attribute field must start with one of the following: :values.",
        "string" => "The :attribute field must be a string.",
        "unique" => "The :attribute has already been taken.",
        "uppercase" => "The :attribute field must be uppercase.",
        "url" => "The :attribute field must be a valid URL.",
        "uuid" => "The :attribute field must be a valid UUID.",
        _ => return None,
    })
}

/// Fills `:placeholder`s (lowercase ASCII names) from `lookup`; unknown ones stay as written.
pub fn format(template: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(at) = rest.find(':') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let len = after
            .find(|c: char| !c.is_ascii_lowercase())
            .unwrap_or(after.len());
        let name = &after[..len];
        match (len, lookup(name)) {
            (1.., Some(value)) => out.push_str(&value),
            _ => {
                out.push(':');
                out.push_str(name);
            }
        }
        rest = &after[len..];
    }
    out.push_str(rest);
    out
}
