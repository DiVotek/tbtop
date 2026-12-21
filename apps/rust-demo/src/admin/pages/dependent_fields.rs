//! `/admin/dependent-fields-demo` — cascading async relations Country → City → User
//! (as `DependentFieldsDemoPage.php`).

use laravel::model::create;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tbtop_admin::prelude::*;

use crate::admin::input::opt_id;
use crate::models::{City, Country, User};

pub struct DependentFieldsDemoPage;

#[derive(Debug, Deserialize)]
struct Selection {
    #[serde(default, deserialize_with = "opt_id")]
    country_id: Option<i64>,
    #[serde(default, deserialize_with = "opt_id")]
    city_id: Option<i64>,
    #[serde(default, deserialize_with = "opt_id")]
    user_id: Option<i64>,
}

/// The name a new country or city is created with from its picker.
#[derive(Debug, Deserialize)]
struct NewPlace {
    name: String,
}

#[async_trait]
impl Page for DependentFieldsDemoPage {
    fn path(&self) -> &str {
        "dependent-fields-demo"
    }

    fn title(&self) -> &str {
        "Dependent fields demo"
    }

    fn nav_group(&self) -> Option<&str> {
        Some("System")
    }

    fn icon(&self) -> Option<&str> {
        Some("globe")
    }

    fn nav_sort(&self) -> i32 {
        97
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.stack((
            s.heading("Cascading async fields"),
            s.display_text(
                "Country, City and User options are all backend queries. City depends on \
                 Country; User depends on City. Changing a parent resets every field below it. \
                 Country and City can be created from the picker.",
            )
            .variant(TextVariant::Muted),
            form(s),
        )))
    }
}

/// A dependency value as a record id (`0`, matching nothing, when empty).
fn dep_id(deps: &Map<String, Value>, field: &str) -> i64 {
    match deps.get(field) {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

async fn create_country(input: NewPlace) -> Result<Value, AdminError> {
    let country = create!(Country { name: &input.name }).await?;
    Ok(json!({ "value": country.id, "label": country.name }))
}

/// A new city belongs to the picked country. `deps` is client input: the country is
/// resolved through its own query.
async fn create_city(input: NewPlace, deps: Map<String, Value>) -> Result<Value, AdminError> {
    let Some(country) = Country::find(dep_id(&deps, "country_id")).await? else {
        return Err(AdminError::Validation(ValidationErrors::from([(
            "name".to_string(),
            vec!["Pick a country first.".to_string()],
        )])));
    };
    // The (country_id, name) index would answer 500: say it as a validation message.
    let taken = City::query()
        .filter(City::country_id.eq(country.id) & City::name.eq(input.name.as_str()))
        .exists()
        .await?;
    if taken {
        return Err(AdminError::Validation(ValidationErrors::from([(
            "name".to_string(),
            vec![format!("{} already has this city.", country.name)],
        )])));
    }
    let city = create!(country.cities() { name: &input.name }).await?;
    Ok(json!({ "value": city.id, "label": city.name }))
}

fn form(s: &S) -> FormBuilder {
    s.form(
        "dependentFieldsDemo",
        tbtop_admin::form_children![
            s.relation("country_id")
                .label("Country")
                .query(|_| Country::query())
                .label_key("name")
                .searchable()
                .creatable(
                    [s.text("name")
                        .label("Name")
                        .required()
                        .max(255)
                        .rules("unique:countries,name")],
                    create_country,
                )
                .nullable()
                .rules("exists:countries,id"),
            s.relation("city_id")
                .label("City")
                .query(|deps| City::query().filter(City::country_id.eq(dep_id(deps, "country_id"))))
                .label_key("name")
                .searchable()
                .depends_on(["country_id"])
                .creatable_with_deps(
                    [s.text("name").label("Name").required().max(255)],
                    create_city,
                )
                .when_parent_empty(WhenParentEmpty::Disabled)
                .helper_text("Disabled until a country is selected.")
                .nullable()
                .rules("exists:cities,id"),
            s.relation("user_id")
                .label("User")
                .query(|deps| User::query().filter(User::city_id.eq(dep_id(deps, "city_id"))))
                .label_key("name")
                .searchable()
                .depends_on(["city_id"])
                .when_parent_empty(WhenParentEmpty::Empty)
                .helper_text("Stays enabled but lists nothing until a city is selected.")
                .nullable()
                .rules("exists:users,id"),
            s.actions_row([s
                .action("save")
                .label("Save selection")
                .color(Color::Primary)
                .submit()]),
        ],
    )
    .record(json!({ "country_id": null, "city_id": null, "user_id": null }))
    .on_submit(|ctx: FormSubmitCtx<Selection>| async move {
        let show = |id: Option<i64>| id.map_or("—".into(), |id| id.to_string());
        let Selection {
            country_id,
            city_id,
            user_id,
        } = ctx.data;
        Ok(Effects::new().notify(format!(
            "Saved: country={}, city={}, user={}",
            show(country_id),
            show(city_id),
            show(user_id),
        )))
    })
}
