//! `/admin/relation-demo` — async option sources side by side (as `RelationDemoPage.php`):
//! a relation over a model query, a select over a static list, a multiple select.

use serde::Deserialize;
use serde_json::{Map, Value, json};
use tbtop_admin::prelude::*;

use crate::admin::input::opt_id;
use crate::models::User;

/// Deliberately not a table: `options_using` is for sources a query cannot reach.
const TIMEZONES: [(&str, &str); 4] = [
    ("Europe/Kyiv", "Kyiv (UTC+2)"),
    ("Europe/Berlin", "Berlin (UTC+1)"),
    ("America/New_York", "New York (UTC-5)"),
    ("Asia/Tokyo", "Tokyo (UTC+9)"),
];

pub struct RelationDemoPage;

#[derive(Debug, Deserialize)]
struct AuthorPick {
    #[serde(default, deserialize_with = "opt_id")]
    author_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct TimezonePick {
    #[serde(default)]
    timezone: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AuthorsPick {
    #[serde(default)]
    authors: Vec<Value>,
}

#[async_trait]
impl Page for RelationDemoPage {
    fn path(&self) -> &str {
        "relation-demo"
    }

    fn title(&self) -> &str {
        "Relation field demo"
    }

    fn nav_group(&self) -> Option<&str> {
        Some("System")
    }

    fn icon(&self) -> Option<&str> {
        Some("globe")
    }

    fn nav_sort(&self) -> i32 {
        98
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.stack((
            s.heading("Async relation field"),
            author_form(s),
            s.heading("Async select over a non-database source"),
            timezone_form(s),
            s.heading("Async multiple select over a query"),
            authors_form(s),
        )))
    }
}

fn save(s: &S, name: &str) -> Node {
    s.actions_row([s.action(name).label("Save").color(Color::Primary).submit()])
}

fn author_form(s: &S) -> FormBuilder {
    s.form(
        "relationDemo",
        tbtop_admin::form_children![
            s.relation("author_id")
                .label("Author")
                .query(|_| User::query())
                .label_key("name")
                .searchable()
                .nullable()
                .rules("exists:users,id"),
            save(s, "save"),
        ],
    )
    .record(json!({ "author_id": null }))
    .on_submit(|ctx: FormSubmitCtx<AuthorPick>| async move {
        let id = ctx.data.author_id.map_or("—".into(), |id| id.to_string());
        Ok(Effects::new().notify(format!("Selected author id: {id}")))
    })
}

/// The timezones whose label contains `search` (all of them for an empty search).
fn timezones(search: &str) -> Vec<FieldOption> {
    let needle = search.to_lowercase();
    TIMEZONES
        .iter()
        .filter(|(_, label)| label.to_lowercase().contains(&needle))
        .map(|(value, label)| FieldOption::new(*value, *label))
        .collect()
}

fn timezone_form(s: &S) -> FormBuilder {
    s.form(
        "selectQueryDemo",
        tbtop_admin::form_children![
            s.select("timezone")
                .label("Timezone")
                .options_using(|search: String, _deps: Map<String, Value>| async move {
                    Ok(timezones(&search))
                })
                .nullable()
                .rule(Rule::is_in(TIMEZONES.map(|(value, _)| value))),
            save(s, "saveTimezone"),
        ],
    )
    .record(json!({ "timezone": "Europe/Kyiv" }))
    .on_submit(|ctx: FormSubmitCtx<TimezonePick>| async move {
        let zone = ctx.data.timezone.unwrap_or_else(|| "—".into());
        Ok(Effects::new().notify(format!("Selected timezone: {zone}")))
    })
}

fn authors_form(s: &S) -> FormBuilder {
    s.form(
        "selectMultiQueryDemo",
        tbtop_admin::form_children![
            s.select("authors")
                .label("Authors")
                .multiple()
                .query(|_| User::query())
                .label_key("name")
                .searchable()
                .search_limit(10)
                .nullable()
                .rule(Rule::Array),
            save(s, "saveAuthors"),
        ],
    )
    .record(json!({ "authors": ["1", "2"] }))
    .on_submit(|ctx: FormSubmitCtx<AuthorsPick>| async move {
        let ids: Vec<String> = ctx
            .data
            .authors
            .iter()
            .map(|id| id.as_str().map_or_else(|| id.to_string(), str::to_owned))
            .collect();
        Ok(Effects::new().notify(format!("Selected authors: {}", ids.join(", "))))
    })
}
