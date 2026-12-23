//! Panel text in the request's language, through Laravel for Rust's translations.
//!
//! Every panel request runs in the panel's UI locale ([`set_locale`]), so `lang::get!` in a
//! host's pages, its validation, and the mails a request sends follow the language the user
//! picked in the panel. Display text written in English (labels, titles, helper text,
//! option labels, navigation) is translated as the page is sent, from the app's
//! `lang/*.json` first and then this crate's own `lang/*.json`; text without a translation
//! stays as written.

use std::collections::HashMap;
use std::sync::LazyLock;

use laravel::context::Context;
use serde_json::{Map, Value};

/// Runs the rest of the request in `locale`. Does nothing outside the application.
pub(crate) fn set_locale(locale: &str) {
    if Context::current().is_some() {
        laravel::lang::set_locale(locale);
    }
}

/// `text`, written in English, in the current language: the text as written without a
/// translation or outside the application.
pub(crate) fn text(text: &str) -> String {
    if text.is_empty() || Context::current().is_none() {
        return text.to_string();
    }
    laravel::lang::get!(text)
}

/// The node options that hold display text (as in the Go stack's `textKeys`).
const TEXT_KEYS: &[&str] = &[
    "label",
    "helperText",
    "placeholder",
    "searchPlaceholder",
    "tooltip",
    "title",
    "heading",
    "description",
];

/// Options whose own text keys are display text too: an action's confirm dialog and modal, a
/// table's empty state.
const TEXT_MAPS: &[&str] = &["confirm", "spec", "emptyState"];

/// Translates the display text of every node of a serialized tree. Only a node's own
/// options are looked at, never its data: a form value or a record that equals a translated
/// text stays as stored.
pub(crate) fn translate_tree(value: &mut Value) {
    match value {
        Value::Object(map) => {
            if map.contains_key("kind")
                && let Some(Value::Object(options)) = map.get_mut("options")
            {
                translate_options(options);
            }
            for child in map.values_mut() {
                translate_tree(child);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(translate_tree),
        _ => {}
    }
}

fn translate_options(options: &mut Map<String, Value>) {
    translate_keys(options, TEXT_KEYS);
    for key in TEXT_MAPS {
        if let Some(Value::Object(nested)) = options.get_mut(*key) {
            translate_keys(nested, TEXT_KEYS);
        }
    }
    // A static option list: its labels are code, as written by the host.
    if let Some(Value::Array(list)) = options.get_mut("options") {
        for item in list {
            if let Value::Object(choice) = item {
                translate_keys(choice, TEXT_KEYS);
            }
        }
    }
}

/// Translates the string values of `keys` in `map`.
pub(crate) fn translate_keys(map: &mut Map<String, Value>, keys: &[&str]) {
    for key in keys {
        if let Some(Value::String(s)) = map.get_mut(*key) {
            *s = text(s);
        }
    }
}

/// Translates `keys` in every object of `value`, at any depth (navigation).
pub(crate) fn translate_keys_deep(value: &mut Value, keys: &[&str]) {
    match value {
        Value::Object(map) => {
            translate_keys(map, keys);
            for child in map.values_mut() {
                translate_keys_deep(child, keys);
            }
        }
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| translate_keys_deep(item, keys)),
        _ => {}
    }
}

/// The client's own strings by key (`actions.save`), as the PHP and Go stacks send them in
/// `tbtop.messages`.
static CLIENT_MESSAGES: LazyLock<HashMap<&'static str, Map<String, Value>>> = LazyLock::new(|| {
    [
        ("en", include_str!("../../resources/lang/messages/en.json")),
        ("uk", include_str!("../../resources/lang/messages/uk.json")),
    ]
    .into_iter()
    .map(|(locale, raw)| {
        let messages = serde_json::from_str(raw).expect("tbtop-admin: messages catalog");
        (locale, messages)
    })
    .collect()
});

/// The client strings of `locale`, the host's own over the bundled ones.
pub(crate) fn client_messages(
    locale: &str,
    host: Option<&HashMap<String, String>>,
) -> Map<String, Value> {
    let mut out = CLIENT_MESSAGES.get(locale).cloned().unwrap_or_default();
    for (key, value) in host.into_iter().flatten() {
        out.insert(key.clone(), Value::String(value.clone()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn outside_the_application_text_stays_as_written() {
        assert_eq!(text("Save"), "Save");
        let mut tree = json!({"kind": "text", "options": {"label": "Title"}});
        translate_tree(&mut tree);
        assert_eq!(tree["options"]["label"], "Title");
    }

    #[test]
    fn the_client_catalog_has_every_bundled_locale() {
        let en = client_messages("en", None);
        let uk = client_messages("uk", None);
        assert!(!en.is_empty());
        assert_eq!(en.keys().collect::<Vec<_>>(), uk.keys().collect::<Vec<_>>());
        assert!(client_messages("de", None).is_empty());
    }

    /// The bundled catalog is the Go stack's: one set of client strings for every stack.
    #[test]
    fn the_client_catalog_matches_the_go_stack() {
        let go = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../go/admin/lang");
        if !go.exists() {
            return; // a published crate, outside the monorepo
        }
        for locale in ["en", "uk"] {
            let raw = std::fs::read_to_string(go.join(format!("{locale}.json"))).unwrap();
            let theirs: Map<String, Value> = serde_json::from_str(&raw).unwrap();
            assert_eq!(
                client_messages(locale, None),
                theirs,
                "{locale}.json drifted from Go"
            );
        }
    }
}
