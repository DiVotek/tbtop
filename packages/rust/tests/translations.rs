//! Panel text in the user's language through Laravel for Rust's translations: the panel's
//! own words from this crate's `lang/*.json`, the client strings in `tbtop.messages`, and
//! the field labels validation messages name.

mod support;

use async_trait::async_trait;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::{InertiaVisit, User};
use tbtop_admin::prelude::*;

struct AccountPage;

#[async_trait]
impl Page for AccountPage {
    fn path(&self) -> &str {
        "account"
    }

    fn title(&self) -> &str {
        "Account"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let form = s.form(
            "account",
            (
                s.text("name").label("Name").required(),
                s.text("headline").label("Headline"),
                s.select("state").options([
                    FieldOption::new("view", "View"),
                    FieldOption::new("x", "Other"),
                ]),
                s.action("save").label("Save").submit(),
            ),
        );
        Ok(s.stack((form,)))
    }
}

fn app() -> laravel::Application {
    let config = PanelConfig::new("admin", "/admin").locales(["en", "uk"]);
    support::app([TabletopAdmin::in_memory(config).page(AccountPage)])
}

/// The first node of `kind` in a serialized tree.
fn find<'a>(tree: &'a Value, kind: &str) -> Option<&'a Value> {
    match tree {
        Value::Object(map) if map.get("kind").and_then(Value::as_str) == Some(kind) => Some(tree),
        Value::Object(map) => map.values().find_map(|v| find(v, kind)),
        Value::Array(items) => items.iter().find_map(|v| find(v, kind)),
        _ => None,
    }
}

#[tokio::test]
async fn a_page_shows_the_panels_words_in_the_users_language() {
    let app = app();
    let user = User::new(1, "Admin", "admin@example.com");
    for (locale, title, name, save, view, client_save) in [
        (
            "uk",
            "Обліковий запис",
            "Ім'я",
            "Зберегти",
            "Переглянути",
            "Зберегти",
        ),
        ("en", "Account", "Name", "Save", "View", "Save"),
    ] {
        let res = app
            .get(format!("/admin/account?locale={locale}"))
            .inertia()
            .acting_as(&user)
            .await;
        res.assert_ok();
        let props = res.json()["props"].clone();
        assert_eq!(props["title"], title, "{locale}: page title");
        let structure = &props["structure"];
        assert_eq!(
            find(structure, "text").unwrap()["options"]["label"],
            name,
            "{locale}"
        );
        assert_eq!(
            find(structure, "action").unwrap()["options"]["label"],
            save,
            "{locale}"
        );
        let options = &find(structure, "select").unwrap()["options"]["options"];
        assert_eq!(options[0]["label"], view, "{locale}: a static option label");
        assert_eq!(
            options[1]["label"], "Other",
            "{locale}: text without a translation"
        );
        assert_eq!(
            props["tbtop"]["messages"]["action.save"], client_save,
            "{locale}"
        );
        assert_eq!(props["tbtop"]["locale"], locale);
    }
}

#[tokio::test]
async fn validation_names_the_field_by_its_translated_label() {
    let app = app();
    let user = User::new(1, "Admin", "admin@example.com");
    for (locale, name) in [("uk", "Ім'я"), ("en", "Name")] {
        let res = app
            .post(format!("/admin/account/forms/account?locale={locale}"))
            .acting_as(&user)
            .json(json!({ "name": "" }))
            .await;
        res.assert_status(422);
        let message = res.json()["errors"]["name"][0]
            .as_str()
            .unwrap_or_default()
            .to_string();
        assert!(message.contains(name), "{locale}: {message}");
    }
}
