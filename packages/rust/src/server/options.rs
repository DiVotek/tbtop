//! The options protocol shared by `select-options`, `relation-search` and table filter
//! options: `{search}` searches, `{value}` resolves one saved value, `{values}` resolves
//! many; `deps` carries the `depends_on()` values.
//!
//! A field with a database `query()` answers from its rows; one with `options_using()`
//! answers from the closure (and `on_load()` for saved values).

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::dsl::FieldBuilder;
use crate::dsl::FieldOption;
use crate::dsl::fields::query::{OptionKeys, OptionRowsFn, OptionsLookup};
use crate::error::AdminError;

#[derive(Debug, Default, Deserialize)]
pub(crate) struct OptionsRequest {
    #[serde(default)]
    search: Option<String>,
    #[serde(default)]
    value: Option<Value>,
    #[serde(default)]
    values: Option<Vec<Value>>,
    #[serde(default)]
    deps: Map<String, Value>,
}

/// What the request asks for.
enum Mode {
    Search(String),
    One(Value),
    Many(Vec<Value>),
}

impl OptionsRequest {
    fn split(self) -> (Mode, Map<String, Value>) {
        let mode = match (self.value, self.values) {
            (Some(value), _) => Mode::One(value),
            (None, Some(values)) => Mode::Many(values),
            (None, None) => Mode::Search(self.search.unwrap_or_default()),
        };
        (mode, self.deps)
    }
}

/// The response body for `request` on `field` (`{options}` or `{option}`).
pub(crate) async fn answer(
    field: &FieldBuilder,
    request: OptionsRequest,
    locale: &str,
) -> Result<Value, AdminError> {
    let (mode, deps) = request.split();
    let found = match field.options_rows {
        Some(ref rows) => from_query(rows, &field.option_keys, &mode, &deps, locale).await?,
        None => from_closure(field, &mode, deps).await?,
    };
    let wire: Vec<Value> = found.iter().map(FieldOption::to_value).collect();
    Ok(match mode {
        Mode::One(_) => json!({ "option": wire.into_iter().next() }),
        Mode::Search(_) | Mode::Many(_) => json!({ "options": wire }),
    })
}

/// Options from the field's database query, saved values in the order asked.
async fn from_query(
    rows: &OptionRowsFn,
    keys: &OptionKeys,
    mode: &Mode,
    deps: &Map<String, Value>,
    locale: &str,
) -> Result<Vec<FieldOption>, AdminError> {
    let (lookup, wanted) = match mode {
        Mode::Search(text) => (OptionsLookup::Search { text: text.clone() }, None),
        Mode::One(value) => (OptionsLookup::Keys(vec![value.clone()]), Some(vec![value])),
        Mode::Many(values) => (
            OptionsLookup::Keys(values.clone()),
            Some(values.iter().collect()),
        ),
    };
    let found: Vec<FieldOption> = rows(deps, &lookup, keys)
        .await?
        .iter()
        .filter_map(|row| row_option(row, keys, locale))
        .collect();
    let Some(wanted) = wanted else {
        return Ok(found);
    };
    Ok(wanted
        .into_iter()
        .filter_map(|value| {
            let needle = key_text(value)?;
            found.iter().find(|o| o.value == needle).cloned()
        })
        .collect())
}

/// `{value: row[value_key], label: row[label_key]}`; `None` for a row without a scalar value.
fn row_option(row: &Map<String, Value>, keys: &OptionKeys, locale: &str) -> Option<FieldOption> {
    let value = key_text(row.get(keys.value_key())?)?;
    let label = row
        .get(keys.label_key())
        .map(|label| label_text(label, locale))
        .unwrap_or_default();
    Some(FieldOption::new(value, label))
}

/// A scalar key as option-value text.
fn key_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

/// A label cell as text: a translatable `{locale: text}` map gives the request locale's
/// text, else its first text.
fn label_text(label: &Value, locale: &str) -> String {
    match label {
        Value::Object(map) => map
            .get(locale)
            .and_then(Value::as_str)
            .or_else(|| map.values().find_map(Value::as_str))
            .unwrap_or_default()
            .to_string(),
        Value::Null | Value::Array(_) => String::new(),
        scalar => key_text(scalar).unwrap_or_default(),
    }
}

/// Options from `options_using()`; saved values through `on_load()`, else the closure's
/// unfiltered list.
async fn from_closure(
    field: &FieldBuilder,
    mode: &Mode,
    deps: Map<String, Value>,
) -> Result<Vec<FieldOption>, AdminError> {
    let values = match mode {
        Mode::Search(text) => {
            return match field.options_query {
                Some(ref query) => query((text.clone(), deps)).await,
                None => Ok(Vec::new()),
            };
        }
        Mode::One(value) => vec![value.clone()],
        Mode::Many(values) => values.clone(),
    };
    if let Some(ref load) = field.options_load {
        return load((values, deps)).await;
    }
    let Some(ref query) = field.options_query else {
        return Ok(Vec::new());
    };
    let needles: Vec<String> = values.iter().filter_map(key_text).collect();
    let all = query((String::new(), deps)).await?;
    Ok(all
        .into_iter()
        .filter(|o| needles.contains(&o.value))
        .collect())
}

#[cfg(test)]
mod tests {
    use laravel::config::database::{ConnectionConfig, Database};
    use laravel::db::{AnyConnection, DatabaseManager, Values, col};
    use serde_json::json;

    use super::*;
    use crate::dsl::S;

    async fn countries() -> AnyConnection {
        let mut config = ConnectionConfig::new("sqlite::memory:");
        config.max_connections = 1;
        let connection = DatabaseManager::new(&Database::default(), ".")
            .connect(config)
            .expect("sqlite connection");
        connection
            .query("create table countries (id integer primary key, name text, code text, active boolean)")
            .statement()
            .await
            .expect("create countries");
        for (id, name, code, active) in [
            (1, "Ukraine", "UA", true),
            (2, "Uruguay", "UY", true),
            (3, "Austria", "AT", true),
            (4, "Utopia", "UT", false),
        ] {
            connection
                .table("countries")
                .insert(
                    Values::new()
                        .set("id", id)
                        .set("name", name)
                        .set("code", code)
                        .set("active", active),
                )
                .await
                .expect("seed countries");
        }
        connection
    }

    async fn ask(field: &FieldBuilder, body: Value) -> Value {
        let request = serde_json::from_value(body).unwrap();
        answer(field, request, "en").await.unwrap()
    }

    #[tokio::test]
    async fn a_query_is_searched_capped_ordered_and_resolved_by_key() {
        let connection = countries().await;
        let field: FieldBuilder = S::new()
            .relation("country_id")
            .query(move |_| connection.table("countries").filter(col("active").eq(true)))
            .label_key("name")
            .search_limit(2)
            .into();

        assert_eq!(
            ask(&field, json!({ "search": "u" })).await,
            json!({ "options": [
                { "value": "3", "label": "Austria" },
                { "value": "1", "label": "Ukraine" },
            ] })
        );
        assert_eq!(
            ask(&field, json!({ "search": "ugu" })).await,
            json!({ "options": [{ "value": "2", "label": "Uruguay" }] })
        );
        assert_eq!(
            ask(&field, json!({ "value": "2" })).await,
            json!({ "option": { "value": "2", "label": "Uruguay" } })
        );
        // The host's own filter applies to resolving too: Utopia is inactive.
        assert_eq!(
            ask(&field, json!({ "value": 4 })).await,
            json!({ "option": null })
        );
        assert_eq!(
            ask(&field, json!({ "values": [3, "1", "99"] })).await,
            json!({ "options": [
                { "value": "3", "label": "Austria" },
                { "value": "1", "label": "Ukraine" },
            ] })
        );
    }

    #[tokio::test]
    async fn value_key_and_a_select_label_key_pick_the_columns() {
        let connection = countries().await;
        let field: FieldBuilder = S::new()
            .select("country")
            .query(move |_| connection.table("countries"))
            .value_key("code")
            .label_key("name")
            .into();
        assert_eq!(
            ask(&field, json!({ "values": ["UT", "AT"] })).await,
            json!({ "options": [
                { "value": "UT", "label": "Utopia" },
                { "value": "AT", "label": "Austria" },
            ] })
        );
    }

    #[laravel::model::model]
    pub struct Country {
        pub id: i64,
        pub name: String,
    }

    #[test]
    fn a_model_query_is_taken_as_is() {
        let field: FieldBuilder = S::new()
            .relation("country_id")
            .query(|_| Country::query().latest(Country::id))
            .label_key("name")
            .into();
        assert!(field.options_rows.is_some());
    }

    #[test]
    fn translatable_labels_pick_the_locale() {
        let label = json!({ "uk": "Україна", "en": "Ukraine" });
        assert_eq!(label_text(&label, "en"), "Ukraine");
        assert_eq!(label_text(&label, "de"), "Україна");
        assert_eq!(label_text(&json!(7), "en"), "7");
    }
}
