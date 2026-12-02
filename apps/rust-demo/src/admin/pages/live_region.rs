//! `/admin/live-region-demo` — a server-rendered card that reloads when the picked user
//! changes (as `LiveRegionDemoPage.php`).

use serde::Deserialize;
use serde_json::{Map, Value, json};
use tbtop_admin::prelude::*;

use crate::admin::input::opt_id;
use crate::models::{City, User};

pub struct LiveRegionDemoPage;

#[derive(Debug, Deserialize)]
struct Pick {
    #[serde(default, deserialize_with = "opt_id")]
    user_id: Option<i64>,
}

#[async_trait]
impl Page for LiveRegionDemoPage {
    fn path(&self) -> &str {
        "live-region-demo"
    }

    fn title(&self) -> &str {
        "Live region demo"
    }

    fn nav_group(&self) -> Option<&str> {
        Some("System")
    }

    fn icon(&self) -> Option<&str> {
        Some("refresh-cw")
    }

    fn nav_sort(&self) -> i32 {
        98
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.stack((
            s.heading("Server-rendered live region"),
            s.display_text(
                "The card below is rendered by a Rust closure. Picking a user posts the current \
                 selection back to the server, the closure runs again, and the fresh nodes \
                 replace the card — no page reload, no custom client code.",
            )
            .variant(TextVariant::Muted),
            form(s),
        )))
    }
}

/// The picked user's card, read from the database on every change.
async fn user_card(deps: Map<String, Value>) -> Result<Vec<Node>, AdminError> {
    let r = S::new();
    let id = match deps.get("user_id") {
        Some(Value::Number(n)) => n.as_i64(),
        Some(Value::String(text)) => text.trim().parse().ok(),
        _ => None,
    };
    let user = match id {
        Some(id) => User::find(id).await?,
        None => None,
    };
    let Some(user) = user else {
        return Ok(vec![
            r.display_alert("Pick a user to see their card.")
                .variant("info")
                .into_node(),
        ]);
    };
    let city = match user.city_id {
        Some(id) => City::query().with(City::country).find(id).await?,
        None => None,
    };
    let (city_name, country_name) = city.map_or(("—".into(), "—".into()), |city| {
        (city.name.clone(), city.country.name.clone())
    });
    Ok(vec![
        r.section()
            .title(user.name.clone())
            .variant(SectionVariant::Card)
            .schema(r.display_key_value([
                ("Email", Value::from(user.email.clone())),
                ("Role", Value::from(user.role.clone())),
                ("City", Value::from(city_name)),
                ("Country", Value::from(country_name)),
            ]))
            .into_node(),
    ])
}

fn form(s: &S) -> FormBuilder {
    s.form(
        "liveRegionDemo",
        tbtop_admin::form_children![
            s.relation("user_id")
                .label("User")
                .query(|_| User::query())
                .label_key("name")
                .searchable()
                .nullable()
                .rules("exists:users,id"),
            s.live_region("userCard")
                .depends_on(["user_id"])
                .render_async(user_card),
            s.actions_row([s
                .action("save")
                .label("Save")
                .color(Color::Primary)
                .submit()]),
        ],
    )
    .record(json!({ "user_id": null }))
    .on_submit(|ctx: FormSubmitCtx<Pick>| async move {
        let id = ctx.data.user_id.map_or("—".into(), |id| id.to_string());
        Ok(Effects::new().notify(format!("Saved user {id}")))
    })
}
