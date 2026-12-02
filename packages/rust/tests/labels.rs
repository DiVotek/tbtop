//! Validation messages name a field by its label, at every endpoint that validates DSL
//! fields: form submit, an action's form, a creatable mini-form and an inline cell edit.
//! The expected messages are the ones PHP's `RuleWalker::collectAttributes` produces.

mod support;

use std::sync::Arc;

use async_trait::async_trait;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};
use tbtop_admin::prelude::*;

struct BriefPage;

#[async_trait]
impl Page for BriefPage {
    fn path(&self) -> &str {
        "brief"
    }

    fn title(&self) -> &str {
        "Brief"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let options = s
            .repeater("options")
            .fields([s.text("code").label("Code").required()]);
        let fields = s.repeater("fields").label("Fields").fields([
            s.text("name").label("Name").required().erase(),
            options.erase(),
        ]);
        let form = s.form(
            "brief",
            (
                s.text("title").label("Title").required(),
                s.text("slug").required(),
                fields,
                s.select("city").creatable_with_deps(
                    [s.text("label").label("City name").required()],
                    |data: Map<String, Value>, _deps: Map<String, Value>| async move {
                        Ok(json!({ "value": "new", "label": data["label"] }))
                    },
                ),
            ),
        );
        let save = s
            .action("save")
            .on_click(|_ctx| async { Ok(Effects::new()) });
        let table = s.table("posts").columns([Column::new("title")
            .label("Post title")
            .text_input()
            .rules("required")]);
        Ok(s.stack((form, save, table)))
    }
}

fn app() -> laravel::Application {
    let driver = InMemoryDriver::new().with_table(
        "posts",
        vec![
            json!({ "id": 1, "title": "Alpha" })
                .as_object()
                .cloned()
                .unwrap_or_default(),
        ],
    );
    let panel = TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin"))
        .driver(Arc::new(driver))
        .page(BriefPage);
    support::app([panel])
}

fn brief() -> Value {
    json!({
        "title": "",
        "slug": "",
        "fields": [{ "name": "", "options": [{ "code": "" }] }],
    })
}

fn assert_brief_errors(errors: &Value) {
    assert_eq!(errors["title"][0], "The Title field is required.");
    // No label: the humanized key, as Laravel falls back to.
    assert_eq!(errors["slug"][0], "The slug field is required.");
    assert_eq!(errors["fields.0.name"][0], "The Name field is required.");
    assert_eq!(
        errors["fields.0.options.0.code"][0],
        "The Code field is required."
    );
}

#[tokio::test]
async fn a_form_submit_names_fields_and_repeater_items_by_label() {
    let res = app().post("/admin/brief/forms/brief").json(brief()).await;
    res.assert_status(422);
    assert_brief_errors(&res.json()["errors"]);
}

#[tokio::test]
async fn an_action_form_names_fields_by_label() {
    let res = app()
        .post("/admin/brief/actions/save")
        .json(json!({ "formName": "brief", "payload": { "form": brief() } }))
        .await;
    res.assert_status(422);
    assert_brief_errors(&res.json()["errors"]);
}

#[tokio::test]
async fn a_creatable_mini_form_names_its_fields_by_label() {
    let res = app()
        .post("/admin/brief/select-create/city")
        .json(json!({ "label": "" }))
        .await;
    res.assert_status(422);
    assert_eq!(
        res.json()["errors"]["label"][0],
        "The City name field is required."
    );
}

#[tokio::test]
async fn an_inline_edit_names_the_column_by_label() {
    let res = app()
        .post("/admin/brief/cells/posts/title")
        .json(json!({ "id": 1, "value": "" }))
        .await;
    res.assert_status(422);
    assert_eq!(
        res.json()["errors"]["title"][0],
        "The Post title field is required."
    );
}

/// PHP's `RuleWalker::collectAttributes` key set over the same fields.
#[test]
fn the_attribute_keys_match_php() {
    let s = S::new();
    let fields = [
        s.text("headline").label("Headline").translatable().erase(),
        s.text("untitled").erase(),
        s.select("tags").label("Tags").multiple().erase(),
        s.repeater("groups")
            .label("Groups")
            .fields([s
                .repeater("items")
                .fields([s.text("sku").label("SKU").erase()])
                .erase()])
            .erase(),
    ];
    let locales = ["en".to_string(), "uk".to_string()];
    let mut keys = tbtop_admin::dsl::attribute_entries_of(fields.iter(), &locales);
    keys.sort();
    let expected: Vec<(String, String)> = [
        ("groups", "Groups"),
        ("groups.*.items.*.sku", "SKU"),
        ("headline.en", "Headline (en)"),
        ("headline.uk", "Headline (uk)"),
        ("tags", "Tags"),
        ("tags.*", "Tags"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    assert_eq!(keys, expected);
}

#[tokio::test]
async fn a_translatable_locale_error_names_the_label_and_locale() {
    let s = S::new();
    let fields = [s.text("headline").label("Headline").translatable().erase()];
    let locales = ["en".to_string(), "uk".to_string()];
    let labels = tbtop_admin::dsl::attribute_entries_of(fields.iter(), &locales);
    // The keys PHP validates a translatable field under (`headline.{locale}`).
    let rules = vec![("headline.uk".to_string(), vec![Rule::Required])];
    let input = json!({ "headline": { "en": "Hi", "uk": "" } });
    let failure = Validator::new()
        .attributes(labels)
        .validate(input.as_object().unwrap_or(&Map::new()), &rules)
        .await
        .expect_err("uk is empty");
    let ValidationFailure::Invalid(errors) = failure else {
        panic!("expected a 422 bag");
    };
    assert_eq!(
        errors["headline.uk"],
        ["The Headline (uk) field is required."]
    );
}
