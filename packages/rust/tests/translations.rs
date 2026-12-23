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

/// The texts the DSL writes itself: the view and create modals, Yes/No options, the copy toast.
struct DefaultsPage;

#[async_trait]
impl Page for DefaultsPage {
    fn path(&self) -> &str {
        "defaults"
    }

    fn title(&self) -> &str {
        "Defaults"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let form = s.form("defaults", (s.radio("published").boolean_options(),));
        let view = s.view_action(
            s.display_value(Value::Null).field("title").into_node(),
            |_: RowCtx| async { Ok(json!({})) },
        );
        let create = s.create_action(
            s.form("createPost", (s.text("title"),)),
            |_: ActionCtx| async { Ok(Effects::new()) },
        );
        let code = s.display_value("A-1").copyable(None);
        Ok(s.stack((form, code, s.actions_row([view, create]))))
    }
}

fn app() -> laravel::Application {
    let config = PanelConfig::new("admin", "/admin").locales(["en", "uk"]);
    support::app([TabletopAdmin::in_memory(config)
        .page(AccountPage)
        .page(DefaultsPage)])
}

/// The first node of `kind` named `name` in a serialized tree.
fn named<'a>(tree: &'a Value, kind: &str, name: &str) -> Option<&'a Value> {
    match tree {
        Value::Object(map)
            if map.get("kind").and_then(Value::as_str) == Some(kind)
                && map.get("name").and_then(Value::as_str) == Some(name) =>
        {
            Some(tree)
        }
        Value::Object(map) => map.values().find_map(|v| named(v, kind, name)),
        Value::Array(items) => items.iter().find_map(|v| named(v, kind, name)),
        _ => None,
    }
}

#[tokio::test]
async fn the_dsls_own_texts_follow_the_users_language() {
    let app = app();
    let user = User::new(1, "Admin", "admin@example.com");
    for (locale, want) in [
        (
            "uk",
            [
                "Так",
                "Ні",
                "Скопійовано",
                "Переглянути",
                "Перегляд запису",
                "Закрити",
                "Створити запис",
            ],
        ),
        (
            "en",
            [
                "Yes",
                "No",
                "Copied",
                "View",
                "View record",
                "Close",
                "Create record",
            ],
        ),
    ] {
        let res = app
            .get(format!("/admin/defaults?locale={locale}"))
            .inertia()
            .acting_as(&user)
            .await;
        res.assert_ok();
        let tree = res.json()["props"]["structure"].clone();
        let radio = &find(&tree, "radio").unwrap()["options"]["options"];
        let view = named(&tree, "action", "view").unwrap();
        let got = [
            &radio[0]["label"],
            &radio[1]["label"],
            &find(&tree, "displayValue").unwrap()["options"]["copyable"]["message"],
            &view["options"]["label"],
            &view["options"]["spec"]["title"],
            &named(&tree, "action", "viewClose").unwrap()["options"]["label"],
            &named(&tree, "action", "create").unwrap()["options"]["spec"]["title"],
        ];
        assert_eq!(
            got.map(|v| v.as_str().unwrap_or_default()),
            want,
            "{locale}"
        );
    }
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
