//! The panel-wide unsaved-changes default (PHP `Panel::unsavedGuard`, Go
//! `Panel.DisableUnsavedGuard`): off, every form ships `guardUnsaved: false`
//! unless it set its own.

use serde_json::{Value, json};
use tbtop_admin::prelude::*;

mod support;
use laravel::testing::MakesHttpRequests;
use support::{InertiaVisit, User};

struct TwoForms;

#[async_trait]
impl Page for TwoForms {
    fn path(&self) -> &str {
        "two-forms"
    }

    fn title(&self) -> &str {
        "Two forms"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let plain = s.form("plain", (s.text("a"),));
        let guarded = s.form("guarded", (s.text("b"),)).unsaved_guard(true);
        Ok(s.stack((plain, guarded)).into_node())
    }
}

fn form_guards(node: &Value, out: &mut Vec<(String, Value)>) {
    match node {
        Value::Object(map) => {
            if map.get("kind") == Some(&json!("form")) {
                let opts = &map["options"];
                out.push((
                    opts["name"].as_str().unwrap_or_default().to_string(),
                    opts.get("guardUnsaved").cloned().unwrap_or(Value::Null),
                ));
            }
            map.values().for_each(|v| form_guards(v, out));
        }
        Value::Array(items) => items.iter().for_each(|v| form_guards(v, out)),
        _ => {}
    }
}

async fn guards(config: PanelConfig) -> Vec<(String, Value)> {
    let admin = TabletopAdmin::in_memory(config).page(TwoForms);
    let app = support::app([admin]);
    let user = User::new(1, "Admin", "admin@example.com");
    let page = app.get("/admin/two-forms").inertia().acting_as(&user).await;
    page.assert_ok();
    let mut out = Vec::new();
    form_guards(&page.json()["props"]["structure"], &mut out);
    out
}

#[tokio::test]
async fn a_panel_without_the_guard_turns_it_off_on_forms_that_did_not_choose() {
    let off = guards(PanelConfig::new("admin", "/admin").unsaved_guard(false)).await;
    assert_eq!(
        off,
        vec![
            ("plain".into(), json!(false)),
            ("guarded".into(), json!(true))
        ]
    );
}

#[tokio::test]
async fn the_default_panel_leaves_forms_alone() {
    let on = guards(PanelConfig::new("admin", "/admin")).await;
    assert_eq!(
        on,
        vec![
            ("plain".into(), Value::Null),
            ("guarded".into(), json!(true))
        ]
    );
}
