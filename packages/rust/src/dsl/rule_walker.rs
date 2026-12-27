//! Validation rules and `:attribute` labels collected from fields (PHP `Dsl/RuleWalker.php`,
//! Node `dsl/ruleWalker.ts`).
//!
//! The walk goes over the fields a form submits (`FormBuilder::all_fields`) and their
//! repeater items, keyed `parent.*.child`. A translatable field validates per content
//! locale (`key.{locale}`), a multiple select or upload per element (`key.*`). The keys of
//! [`rule_entries_of`] and [`attribute_entries_of`] line up so an error names the label.

use super::fields::FieldBuilder;
use super::rules::Rule;
use serde_json::Value;

/// Whole-field rules: on `key.*` the implicit family never runs for `[]`. `distinct` is not
/// one: it compares sibling `key.*` values, so on `key` it would always pass.
const FIELD_LEVEL: [&str; 8] = [
    "nullable", "array", "min", "max", "size", "between", "present", "filled",
];
const FIELD_LEVEL_PREFIXES: [&str; 3] = ["required", "missing", "prohibited"];

/// The content locales a translatable field validates under, and the default one that
/// takes the field's own rules (PHP `tbtop-admin.content_locales` /
/// `default_content_locale`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentLocales {
    locales: Vec<String>,
    default: String,
}

impl ContentLocales {
    /// `default` counts only when it is one of `locales`; otherwise the first locale is
    /// the default (`en` when there are none).
    #[must_use]
    pub fn new(locales: impl IntoIterator<Item = impl Into<String>>, default: &str) -> Self {
        let locales: Vec<String> = locales.into_iter().map(Into::into).collect();
        let default = if locales.iter().any(|l| l == default) {
            default.to_string()
        } else {
            locales.first().cloned().unwrap_or_else(|| "en".into())
        };
        Self { locales, default }
    }

    /// The locales, in configured order.
    #[must_use]
    pub fn locales(&self) -> &[String] {
        &self.locales
    }

    /// The locale that takes a translatable field's own rules.
    #[must_use]
    pub fn default_locale(&self) -> &str {
        &self.default
    }
}

impl Default for ContentLocales {
    fn default() -> Self {
        Self::new(["en"], "en")
    }
}

/// The `(field_path, rules)` entries of `fields`, in document order. A rule-less field
/// gets `nullable` so it stays in the validated data; a translatable one `key` →
/// `nullable|array` plus `key.{locale}` (the default locale takes the field's rules, the
/// others `nullable`, unless `rules_for_locale` replaced them); a multiple select its
/// field-level rules on `key` after `array` and the rest on `key.*`; an upload holds path
/// strings (`string`, per element when multiple, `max:{max_files}` implied).
pub fn rule_entries_of<'a>(
    fields: impl IntoIterator<Item = &'a FieldBuilder>,
    locales: &ContentLocales,
) -> Vec<(String, Vec<Rule>)> {
    let mut out = Vec::new();
    for field in fields {
        collect_rules("", field, locales, &mut out);
    }
    out
}

fn collect_rules(
    prefix: &str,
    field: &FieldBuilder,
    locales: &ContentLocales,
    out: &mut Vec<(String, Vec<Rule>)>,
) {
    let path = join(prefix, field.name());
    if field.is_translatable_leaf() {
        out.extend(translatable_rules(field, &path, locales));
        return;
    }
    out.extend(field_rules(field, &path, field.field_rules().to_vec()));
    let item_prefix = format!("{path}.*");
    for nested in &field.nested_fields {
        collect_rules(&item_prefix, nested, locales, out);
    }
}

/// The entries of one non-translatable value under `key`.
fn field_rules(field: &FieldBuilder, key: &str, entries: Vec<Rule>) -> Vec<(String, Vec<Rule>)> {
    let entries = if field.kind() == "number" {
        with_numeric_rule(entries)
    } else {
        entries
    };
    let declared = entries.len();
    let entries = with_options_rule(static_option_values(field), entries);
    match field.kind() {
        "select" if field.is_multiple() => multiple_select_rules(key, entries),
        // A checkbox list / toggle buttons splits only when its options imply `in`: its
        // declared rules otherwise keep applying to the whole value.
        _ if is_list(field) && entries.len() > declared => multiple_select_rules(key, entries),
        "upload" if field.is_multiple() => multiple_upload_rules(field, key, entries),
        "upload" => vec![(key.to_string(), single_upload_rules(entries))],
        // The picker keeps from <= to; a crafted request is checked here.
        "daterange" => {
            let mut entries = if entries.is_empty() {
                vec![Rule::Nullable]
            } else {
                entries
            };
            entries.push(Rule::DaterangeOrder);
            vec![(key.to_string(), entries)]
        }
        _ if entries.is_empty() => vec![(key.to_string(), vec![Rule::Nullable])],
        _ => vec![(key.to_string(), entries)],
    }
}

fn translatable_rules(
    field: &FieldBuilder,
    key: &str,
    locales: &ContentLocales,
) -> Vec<(String, Vec<Rule>)> {
    let mut out = vec![(key.to_string(), vec![Rule::Nullable, Rule::Array])];
    for locale in locales.locales() {
        let dot_key = format!("{key}.{locale}");
        let own = field.field_rules();
        let entries = match field.locale_rules(locale) {
            Some(rules) => rules.to_vec(),
            None if locale == locales.default_locale() && !own.is_empty() => own.to_vec(),
            // An upload's default locale keeps its empty list (it becomes `nullable|string`).
            None if locale == locales.default_locale() && field.kind() == "upload" => Vec::new(),
            None => vec![Rule::Nullable],
        };
        if field.kind() == "upload" {
            out.extend(field_rules(field, &dot_key, entries));
        } else {
            out.push((dot_key, entries));
        }
    }
    out
}

/// The kinds whose static options bound the value.
const CHOICE_KINDS: [&str; 4] = ["select", "radio", "checkboxlist", "togglebuttons"];

/// Whether the value is a list checked per element under `key.*`: a checkbox list, or a
/// multiple select / toggle buttons.
fn is_list(field: &FieldBuilder) -> bool {
    field.kind() == "checkboxlist"
        || (matches!(field.kind(), "select" | "togglebuttons") && field.is_multiple())
}

/// The values a choice field's static options bound it to; `None` for an open source (an
/// async or creatable select) or after `allow_any_value`.
fn static_option_values(field: &FieldBuilder) -> Option<Vec<String>> {
    let open = field.any_value
        || field.options.get("async").and_then(Value::as_bool) == Some(true)
        || field.options.contains_key("create");
    if open || !CHOICE_KINDS.contains(&field.kind()) {
        return None;
    }
    field
        .options
        .get("options")?
        .as_array()
        .map(|items| option_values(items))
}

/// The `value`s of a wire option list, as the strings form data carries.
pub(crate) fn option_values(items: &[Value]) -> Vec<String> {
    items
        .iter()
        .filter_map(|o| o.get("value"))
        .map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Bool(true) => "1".into(),
            Value::Null | Value::Bool(false) => String::new(),
            other => other.to_string(),
        })
        .collect()
}

/// `rules` plus the `in` rule fixed option `values` imply (PHP `StaticOptionsRule`):
/// `nullable` first when nothing demands a value, so an empty value stays legal. A
/// declared `in` rule wins; no options, no rule.
pub(crate) fn with_options_rule(values: Option<Vec<String>>, mut rules: Vec<Rule>) -> Vec<Rule> {
    let Some(values) = values else { return rules };
    if values.is_empty() || rules.iter().any(|r| matches!(r, Rule::In(_))) {
        return rules;
    }
    rules = nullable_unless_demanded(rules);
    let mut unique: Vec<String> = Vec::with_capacity(values.len());
    for value in values {
        if !unique.contains(&value) {
            unique.push(value);
        }
    }
    rules.push(Rule::In(unique));
    rules
}

/// `rules` plus `numeric` (and `nullable` unless a rule demands a value) for a number
/// input, a number field and an inline number column alike (PHP `NumericRule`): the
/// client sends text it could not read as a number as typed, so that text fails instead
/// of being saved. A declared `numeric` keeps the rules as they are.
pub(crate) fn with_numeric_rule(mut rules: Vec<Rule>) -> Vec<Rule> {
    if rules.iter().any(|r| matches!(r, Rule::Numeric)) {
        return rules;
    }
    rules.push(Rule::Numeric);
    nullable_unless_demanded(rules)
}

/// `rules` plus `nullable` unless one of nullable/required/filled/present/accepted is
/// there, so an empty value stays legal. Every list value gets it too: the client
/// submits null for a list it emptied (last file removed, dependent reset).
fn nullable_unless_demanded(mut rules: Vec<Rule>) -> Vec<Rule> {
    let demands = rules.iter().any(|r| {
        matches!(
            r,
            Rule::Nullable | Rule::Required | Rule::Filled | Rule::Present | Rule::Accepted
        )
    });
    if !demands {
        rules.push(Rule::Nullable);
    }
    rules
}

/// `key` gets `array` and the field-level rules; `key.*` the rest, when there are any.
fn multiple_select_rules(key: &str, entries: Vec<Rule>) -> Vec<(String, Vec<Rule>)> {
    let (field_level, element) = split(entries);
    let mut out = vec![(key.to_string(), nullable_unless_demanded(field_level))];
    if !element.is_empty() {
        out.push((format!("{key}.*"), element));
    }
    out
}

fn multiple_upload_rules(
    field: &FieldBuilder,
    key: &str,
    entries: Vec<Rule>,
) -> Vec<(String, Vec<Rule>)> {
    let (mut field_level, rest) = split(entries);
    let has_max = field_level.iter().any(|rule| matches!(rule, Rule::Max(_)));
    if let (false, Some(max)) = (has_max, field.max_files_limit()) {
        #[allow(clippy::cast_precision_loss)] // a file count is far below 2^52
        field_level.push(Rule::Max(max as f64));
    }
    let mut element = vec![Rule::String];
    element.extend(rest);
    vec![
        (key.to_string(), nullable_unless_demanded(field_level)),
        (format!("{key}.*"), element),
    ]
}

fn single_upload_rules(mut entries: Vec<Rule>) -> Vec<Rule> {
    if entries.is_empty() {
        return vec![Rule::Nullable, Rule::String];
    }
    if !entries.contains(&Rule::String) {
        entries.push(Rule::String);
    }
    entries
}

/// `(array + field-level rules, element rules)`.
fn split(entries: Vec<Rule>) -> (Vec<Rule>, Vec<Rule>) {
    let mut field_level = vec![Rule::Array];
    let mut element = Vec::new();
    for rule in entries {
        if !is_field_level(rule.name()) {
            element.push(rule);
        } else if rule != Rule::Array {
            field_level.push(rule);
        }
    }
    (field_level, element)
}

fn is_field_level(name: &str) -> bool {
    FIELD_LEVEL.contains(&name) || FIELD_LEVEL_PREFIXES.iter().any(|p| name.starts_with(p))
}

/// Validator `:attribute` labels of `fields` (PHP `RuleWalker::collectAttributes`), so an
/// error names the field's label instead of its key: `items.*.name` → `Name`.
///
/// Keyed like [`rule_entries_of`]. A field without a label adds nothing (the validator
/// humanizes its key); a translatable one adds `key.{locale}` → `Label (locale)` per
/// content locale; a multiple select or upload repeats its keys under `key.*`; repeater
/// items are keyed `key.*.child`.
pub fn attribute_entries_of<'a>(
    fields: impl IntoIterator<Item = &'a FieldBuilder>,
    locales: &ContentLocales,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for field in fields {
        collect_attributes("", field, locales, &mut out);
    }
    out
}

fn collect_attributes(
    prefix: &str,
    field: &FieldBuilder,
    locales: &ContentLocales,
    out: &mut Vec<(String, String)>,
) {
    let path = join(prefix, field.name());
    if let Some(label) = field.label_text() {
        let own: Vec<(String, String)> = if field.is_translatable_leaf() {
            locales
                .locales()
                .iter()
                .map(|locale| (format!("{path}.{locale}"), format!("{label} ({locale})")))
                .collect()
        } else {
            vec![(path.clone(), label.to_string())]
        };
        if is_list(field) || (field.kind() == "upload" && field.is_multiple()) {
            out.extend(
                own.iter()
                    .map(|(key, label)| (format!("{key}.*"), label.clone())),
            );
        }
        out.extend(own);
    }
    let item_prefix = format!("{path}.*");
    for nested in &field.nested_fields {
        collect_attributes(&item_prefix, nested, locales, out);
    }
}

fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{prefix}.{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsl::S;

    fn strings(entries: Vec<(String, Vec<Rule>)>) -> Vec<(String, String)> {
        entries
            .into_iter()
            .map(|(key, rules)| {
                let list: Vec<String> = rules.iter().map(Rule::to_rule_string).collect();
                (key, list.join("|"))
            })
            .collect()
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    /// The client submits null for a list it emptied (last file removed, dependent reset)
    /// and for a record whose JSON column is NULL; that must save unless a rule demands
    /// a value.
    #[tokio::test]
    async fn an_empty_list_value_passes_unless_required() {
        let s = S::new();
        let locales = ContentLocales::default();
        let data: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(r#"{"tags": null, "gallery": null}"#).unwrap();
        let optional = [
            s.select("tags").multiple().erase(),
            s.upload("gallery").multiple().erase(),
        ];
        let rules = rule_entries_of(optional.iter(), &locales);
        assert!(crate::validation::validate(&data, &rules).await.is_ok());

        let required = [
            s.select("tags").multiple().required().erase(),
            s.upload("gallery").multiple().required().erase(),
        ];
        let rules = rule_entries_of(required.iter(), &locales);
        assert!(crate::validation::validate(&data, &rules).await.is_err());
    }

    /// The rule sets PHP's `RuleWalker::collect` gives the same fields.
    #[test]
    fn the_rule_keys_match_php() {
        let s = S::new();
        let fields = [
            s.text("title").translatable().required().erase(),
            s.textarea("body")
                .translatable()
                .rules_for_locale("uk", "max:5")
                .erase(),
            s.select("tags")
                .multiple()
                .rules("required|in:a,b|distinct")
                .erase(),
            s.select("flags").multiple().rules("max:2").erase(),
            s.upload("cover").erase(),
            s.upload("gallery")
                .multiple()
                .max_files(4)
                .rules("required")
                .erase(),
            s.upload("docs").multiple().rules("max:9").erase(),
        ];
        let locales = ContentLocales::new(["en", "uk"], "en");
        assert_eq!(
            strings(rule_entries_of(fields.iter(), &locales)),
            pairs(&[
                ("title", "nullable|array"),
                ("title.en", "required"),
                ("title.uk", "nullable"),
                ("body", "nullable|array"),
                ("body.en", "nullable"),
                ("body.uk", "max:5"),
                ("tags", "array|required"),
                ("tags.*", "in:a,b|distinct"),
                ("flags", "array|max:2|nullable"),
                ("cover", "nullable|string"),
                ("gallery", "array|required|max:4"),
                ("gallery.*", "string"),
                ("docs", "array|max:9|nullable"),
                ("docs.*", "string"),
            ])
        );
    }

    /// Static options imply `in` (PHP `StaticOptionsRule`): `nullable` first unless a rule
    /// demands a value, per element for a list, none for an open source, after
    /// `allow_any_value` or next to a declared `in`.
    #[test]
    fn static_options_imply_an_in_rule() {
        use crate::dsl::fields::FieldOption;
        let opts = || {
            [
                FieldOption::new("draft", "Draft"),
                FieldOption::new("published", "Published").disabled(true),
            ]
        };
        let s = S::new();
        let fields = [
            s.select("status").options(opts()).erase(),
            s.radio("kind").options(opts()).required().erase(),
            s.togglebuttons("mode")
                .options(opts())
                .rules("string")
                .erase(),
            s.checkboxlist("tags").options(opts()).erase(),
            s.select("labels")
                .multiple()
                .options(opts())
                .rules("required")
                .erase(),
            s.select("role").options(opts()).rules("in:draft").erase(),
            s.radio("legacy").options(opts()).allow_any_value().erase(),
            s.select("author")
                .options_using(|_, _| async { Ok(Vec::new()) })
                .erase(),
            s.checkboxlist("bare").erase(),
        ];
        assert_eq!(
            strings(rule_entries_of(fields.iter(), &ContentLocales::default())),
            pairs(&[
                ("status", "nullable|in:draft,published"),
                ("kind", "required|in:draft,published"),
                ("mode", "string|nullable|in:draft,published"),
                ("tags", "array|nullable"),
                ("tags.*", "in:draft,published"),
                ("labels", "array|required"),
                ("labels.*", "in:draft,published"),
                ("role", "in:draft"),
                ("legacy", "nullable"),
                ("author", "nullable"),
                ("bare", "nullable"),
            ])
        );
    }

    #[test]
    fn a_number_field_implies_numeric() {
        let s = S::new();
        let fields = [
            s.number("price").erase(),
            s.number("stock").required().rules("min:0").erase(),
            s.number("rating").rules("numeric").erase(),
        ];
        assert_eq!(
            strings(rule_entries_of(fields.iter(), &ContentLocales::default())),
            pairs(&[
                ("price", "numeric|nullable"),
                ("stock", "required|min:0|numeric"),
                ("rating", "numeric"),
            ])
        );
    }

    #[test]
    fn the_default_locale_falls_back_to_the_first_content_locale() {
        let locales = ContentLocales::new(["uk", "en"], "de");
        assert_eq!(locales.default_locale(), "uk");
        let s = S::new();
        let fields = [s.text("title").translatable().required().erase()];
        assert_eq!(
            strings(rule_entries_of(fields.iter(), &locales)),
            pairs(&[
                ("title", "nullable|array"),
                ("title.uk", "required"),
                ("title.en", "nullable"),
            ])
        );
    }
}
