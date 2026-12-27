//! `SqlDriver` against an in-memory SQLite database.

use laravel::config::database::{ConnectionConfig, Database};
use laravel::db::{Connection, DatabaseManager};
use laravel::model::model;
use serde_json::{Map, Value, json};

use super::*;
use crate::dsl::rules::{IntoRules, Rule};
use crate::validation::{ValidationFailure, Validator};

async fn database() -> Connection {
    let mut config = ConnectionConfig::new("sqlite::memory:");
    // One connection, so every query sees the same in-memory database.
    config.max_connections = 1;
    let connection = DatabaseManager::new(&Database::default(), ".")
        .connect(config)
        .expect("sqlite connection");
    connection
        .query(
            "create table posts (id integer primary key, title varchar(255) not null, \
             status varchar(20), views integer not null, rating real, published boolean, \
             published_at datetime, meta json, sort integer)",
        )
        .statement()
        .await
        .expect("create posts");
    let rows = [
        (
            1,
            "Alpha",
            Some("draft"),
            10,
            1.5,
            true,
            "2024-01-01 09:00:00",
        ),
        (
            2,
            "Beta 100%",
            Some("live"),
            20,
            2.5,
            false,
            "2024-01-15 12:00:00",
        ),
        (3, "Gamma", None, 30, 3.0, true, "2024-01-31 18:30:00"),
        (
            4,
            "alpha two",
            Some("live"),
            40,
            4.0,
            false,
            "2024-02-02 08:00:00",
        ),
    ];
    for (id, title, status, views, rating, published, at) in rows {
        connection
            .table("posts")
            .insert(
                Values::new()
                    .set("id", id)
                    .set("title", title)
                    .set("status", status)
                    .set("views", views)
                    .set("rating", rating)
                    .set("published", published)
                    .set("published_at", at)
                    .set("meta", r#"{"tags":["a"]}"#)
                    .set("sort", id),
            )
            .await
            .expect("seed posts");
    }
    connection
}

async fn driver() -> SqlDriver {
    SqlDriver::on(database().await)
}

fn ids(result: &QueryResult) -> Vec<i64> {
    result
        .rows
        .iter()
        .map(|row| row["id"].as_i64().expect("integer id"))
        .collect()
}

async fn matching(driver: &SqlDriver, clause: Clause) -> Vec<i64> {
    let mut query = TableQuery::new();
    query.clauses.push(clause);
    query.sort_field = Some("id".into());
    ids(&driver.query(&"posts".into(), &query).await.expect("query"))
}

fn eq(field: &str, value: Value) -> Clause {
    Clause::Eq {
        field: field.into(),
        value,
    }
}

#[tokio::test]
async fn rows_come_back_as_typed_json() {
    let driver = driver().await;
    let result = driver
        .query(&"posts".into(), &TableQuery::new())
        .await
        .unwrap();
    assert_eq!(result.total, 4);
    assert_eq!(
        Value::Object(result.rows[0].clone()),
        json!({
            "id": 1, "title": "Alpha", "status": "draft", "views": 10, "rating": 1.5,
            "published": true, "published_at": "2024-01-01 09:00:00",
            "meta": { "tags": ["a"] }, "sort": 1,
        })
    );
    assert_eq!(result.rows[2]["status"], Value::Null);
}

#[tokio::test]
async fn every_clause_maps_to_a_predicate() {
    let driver = driver().await;
    assert_eq!(matching(&driver, eq("status", json!("live"))).await, [2, 4]);
    assert_eq!(matching(&driver, eq("status", Value::Null)).await, [3]);
    // Request strings bind as the column's type.
    assert_eq!(matching(&driver, eq("views", json!("20"))).await, [2]);
    assert_eq!(matching(&driver, eq("published", json!("1"))).await, [1, 3]);
    assert!(
        matching(&driver, eq("views", json!("abc")))
            .await
            .is_empty()
    );

    let within = |values: Value| Clause::In {
        field: "status".into(),
        values: values.as_array().unwrap().clone(),
    };
    assert_eq!(
        matching(&driver, within(json!(["draft", "live"]))).await,
        [1, 2, 4]
    );
    assert_eq!(
        matching(&driver, within(json!(["draft", null]))).await,
        [1, 3]
    );
    assert_eq!(matching(&driver, within(json!([]))).await, [1, 2, 3, 4]);

    let contains = |text: &str| Clause::Contains {
        field: "title".into(),
        text: text.into(),
    };
    assert_eq!(matching(&driver, contains("ALPHA")).await, [1, 4]);
    // LIKE wildcards in the text match only themselves.
    assert_eq!(matching(&driver, contains("%")).await, [2]);

    let gte = Clause::Gte {
        field: "views".into(),
        value: json!("30"),
    };
    assert_eq!(matching(&driver, gte).await, [3, 4]);
    let lte = Clause::Lte {
        field: "rating".into(),
        value: json!(2.5),
    };
    assert_eq!(matching(&driver, lte).await, [1, 2]);
    // A day bound keeps the whole day on a date-time column.
    let until = Clause::Lte {
        field: "published_at".into(),
        value: json!("2024-01-31"),
    };
    assert_eq!(matching(&driver, until).await, [1, 2, 3]);
    let since = Clause::Gte {
        field: "published_at".into(),
        value: json!("2024-01-15"),
    };
    assert_eq!(matching(&driver, since).await, [2, 3, 4]);
}

#[tokio::test]
async fn search_sort_and_pagination() {
    let driver = driver().await;
    let mut query = TableQuery::new();
    query.search_fields = vec!["title".into(), "status".into()];
    query.search_text = Some(" alpha ".into());
    assert_eq!(
        ids(&driver.query(&"posts".into(), &query).await.unwrap()),
        [1, 4]
    );
    query.search_text = Some("live".into());
    assert_eq!(
        ids(&driver.query(&"posts".into(), &query).await.unwrap()),
        [2, 4]
    );

    let mut query = TableQuery::new();
    query.sort_field = Some("views".into());
    query.sort_dir = SortDir::Desc;
    assert_eq!(
        ids(&driver.query(&"posts".into(), &query).await.unwrap()),
        [4, 3, 2, 1]
    );
    query.sort_dir = SortDir::Asc;
    assert_eq!(
        ids(&driver.query(&"posts".into(), &query).await.unwrap()),
        [1, 2, 3, 4]
    );

    query.per_page = 3;
    query.page = 2;
    let page = driver.query(&"posts".into(), &query).await.unwrap();
    assert_eq!((ids(&page), page.total), (vec![4], 4));
    query.page = 9;
    assert!(
        driver
            .query(&"posts".into(), &query)
            .await
            .unwrap()
            .rows
            .is_empty()
    );

    let mut live = TableQuery::new();
    live.clauses.push(eq("status", json!("live")));
    assert_eq!(driver.count(&"posts".into(), &live).await.unwrap(), 2);
}

#[tokio::test]
async fn aggregates_run_in_sql() {
    let driver = driver().await;
    let all = TableQuery::new();
    let aggregate = |func, field: &'static str| {
        let driver = driver.clone();
        let all = all.clone();
        async move {
            driver
                .aggregate(&"posts".into(), &all, func, field)
                .await
                .unwrap()
        }
    };
    assert_eq!(aggregate(Aggregate::Count, "id").await, json!(4));
    assert_eq!(aggregate(Aggregate::Sum, "views").await, json!(100));
    assert_eq!(aggregate(Aggregate::Avg, "views").await, json!(25.0));
    assert_eq!(aggregate(Aggregate::Min, "rating").await, json!(1.5));
    assert_eq!(aggregate(Aggregate::Max, "title").await, json!("alpha two"));

    let mut none = TableQuery::new();
    none.clauses.push(eq("status", json!("archived")));
    let sum = driver
        .aggregate(&"posts".into(), &none, Aggregate::Sum, "views")
        .await
        .unwrap();
    assert_eq!(sum, Value::Null);
}

#[tokio::test]
async fn update_row_writes_typed_values() {
    let driver = driver().await;
    let patch: Map<String, Value> = serde_json::from_value(
        json!({ "title": "Renamed", "views": "99", "published": "false", "status": null }),
    )
    .unwrap();
    driver
        .update_row(&"posts".into(), &json!("1"), &patch)
        .await
        .unwrap();
    let row = &driver
        .query(&"posts".into(), &TableQuery::new())
        .await
        .unwrap()
        .rows[0];
    assert_eq!(
        (
            &row["title"],
            &row["views"],
            &row["published"],
            &row["status"]
        ),
        (&json!("Renamed"), &json!(99), &json!(false), &Value::Null)
    );

    let missing = driver.update_row(&"posts".into(), &json!(42), &patch).await;
    assert!(matches!(missing, Err(DriverError::RecordNotFound { .. })));
    let bad: Map<String, Value> = serde_json::from_value(json!({ "views": "many" })).unwrap();
    let rejected = driver.update_row(&"posts".into(), &json!(1), &bad).await;
    assert!(matches!(rejected, Err(DriverError::Unsupported(_))));
}

#[tokio::test]
async fn reorder_is_one_transaction() {
    let driver = driver().await;
    let order = |driver: SqlDriver| async move {
        let mut query = TableQuery::new();
        query.sort_field = Some("sort".into());
        ids(&driver.query(&"posts".into(), &query).await.unwrap())
    };
    driver
        .reorder(
            &"posts".into(),
            "sort",
            &[json!(3), json!(1), json!(4), json!(2)],
            0,
        )
        .await
        .unwrap();
    assert_eq!(order(driver.clone()).await, [3, 1, 4, 2]);

    // The missing id fails after two writes, and both roll back.
    let failed = driver
        .reorder(&"posts".into(), "sort", &[json!(2), json!(4), json!(99)], 0)
        .await;
    assert!(matches!(failed, Err(DriverError::RecordNotFound { .. })));
    assert_eq!(order(driver).await, [3, 1, 4, 2]);
}

/// A reorder on page 2 writes after page 1's positions, not over them.
#[tokio::test]
async fn reorder_with_an_offset_writes_after_the_previous_pages() {
    let driver = driver().await;
    driver
        .reorder(&"posts".into(), "sort", &[json!(2), json!(1)], 10)
        .await
        .unwrap();
    let sort = |id: i64| {
        let driver = driver.clone();
        async move {
            let rows = driver
                .query(&"posts".into(), &TableQuery::new())
                .await
                .unwrap();
            rows.rows
                .iter()
                .find(|r| r["id"] == json!(id))
                .map(|r| r["sort"].clone())
        }
    };
    assert_eq!(sort(2).await, Some(json!(11)));
    assert_eq!(sort(1).await, Some(json!(12)));
}

#[tokio::test]
async fn unique_and_exists_validate_through_the_driver() {
    let driver = driver().await;
    let validator = Validator::new().driver(&driver);
    let entries = |list: &[(&str, &str)]| -> Vec<(String, Vec<Rule>)> {
        list.iter()
            .map(|(key, rules)| ((*key).to_string(), (*rules).into_rules(key)))
            .collect()
    };
    let data = |value: Value| -> Map<String, Value> { serde_json::from_value(value).unwrap() };

    let taken = validator
        .validate(
            &data(json!({ "title": "Alpha", "post_id": 99 })),
            &entries(&[
                ("title", "unique:posts,title"),
                ("post_id", "exists:posts,id"),
            ]),
        )
        .await;
    let Err(ValidationFailure::Invalid(errors)) = taken else {
        panic!("expected errors, got {taken:?}")
    };
    assert_eq!(errors.len(), 2);

    let fine = validator
        .validate(
            &data(json!({ "title": "Alpha", "post_id": "2" })),
            &entries(&[
                ("title", "unique:posts,title,1"),
                ("post_id", "exists:posts,id"),
            ]),
        )
        .await;
    assert!(fine.is_ok(), "{fine:?}");
}

#[tokio::test]
async fn unique_ignores_by_the_driver_key() {
    let driver = driver().await.key_name("views");
    let keyed = TableSource::named("posts").key("id");
    assert_eq!(driver.key_for(&keyed), "id");
    assert_eq!(driver.key_for(&"posts".into()), "views");
    let validator = Validator::new().driver(&driver);
    let data: Map<String, Value> = serde_json::from_value(json!({ "title": "Alpha" })).unwrap();
    let entries = |rules: &str| vec![("title".to_string(), rules.into_rules("title"))];
    // Alpha's key is its `views` (10), not its `id` (1).
    let own = validator
        .validate(&data, &entries("unique:posts,title,10"))
        .await;
    assert!(own.is_ok(), "{own:?}");
    let by_id = validator
        .validate(&data, &entries("unique:posts,title,1"))
        .await;
    assert!(matches!(by_id, Err(ValidationFailure::Invalid(_))));
}

#[tokio::test]
async fn column_names_outside_the_table_are_rejected() {
    let driver = driver().await;
    let attempts = [
        "title; drop table posts",
        "id) or 1=1 --",
        "secret",
        "posts.title",
        "meta->tags",
        "*",
    ];
    for field in attempts {
        let mut sorted = TableQuery::new();
        sorted.sort_field = Some(field.into());
        let result = driver.query(&"posts".into(), &sorted).await;
        assert!(
            matches!(result, Err(DriverError::Unsupported(_))),
            "{field}"
        );

        let mut filtered = TableQuery::new();
        filtered.clauses.push(eq(field, json!(1)));
        let result = driver.query(&"posts".into(), &filtered).await;
        assert!(
            matches!(result, Err(DriverError::Unsupported(_))),
            "{field}"
        );

        let summary = driver
            .aggregate(&"posts".into(), &TableQuery::new(), Aggregate::Sum, field)
            .await;
        assert!(
            matches!(summary, Err(DriverError::Unsupported(_))),
            "{field}"
        );
    }
    let unknown = driver
        .query(&"posts; drop table posts".into(), &TableQuery::new())
        .await;
    assert!(matches!(unknown, Err(DriverError::UnknownSource(_))));
    let missing = driver.query(&"nope".into(), &TableQuery::new()).await;
    assert!(matches!(missing, Err(DriverError::UnknownSource(_))));
    // The table survived.
    assert_eq!(
        driver
            .count(&"posts".into(), &TableQuery::new())
            .await
            .unwrap(),
        4
    );
}

#[tokio::test]
async fn declared_columns_narrow_what_a_source_exposes() {
    let driver = SqlDriver::on(database().await);
    let drafts = TableSource::named("posts").columns(["title"]);
    let mut query = TableQuery::new();
    query.sort_field = Some("views".into());
    assert!(matches!(
        driver.query(&drafts, &query).await,
        Err(DriverError::Unsupported(_))
    ));
    // Rows carry only the declared columns and the key.
    let rows = driver
        .query(&drafts, &TableQuery::new())
        .await
        .unwrap()
        .rows;
    assert_eq!(
        Value::Object(rows[0].clone()),
        json!({ "id": 1, "title": "Alpha" })
    );
    // The key stays addressable for edits.
    let patch: Map<String, Value> = serde_json::from_value(json!({ "title": "T" })).unwrap();
    driver.update_row(&drafts, &json!(2), &patch).await.unwrap();
}

#[model]
pub struct Post {
    pub id: i64,
    pub title: String,
    pub views: i64,
}

#[tokio::test]
async fn a_model_source_reads_its_table_key_and_columns() {
    let driver = SqlDriver::on(database().await);
    let articles = TableSource::model::<Post>();
    assert_eq!(articles.name(), "posts");
    assert_eq!(articles.key_column(), Some("id"));
    let mut query = TableQuery::new();
    query.sort_field = Some("views".into());
    query.sort_dir = SortDir::Desc;
    let result = driver.query(&articles, &query).await.unwrap();
    assert_eq!(ids(&result), [4, 3, 2, 1]);
    query.sort_field = Some("rating".into());
    assert!(matches!(
        driver.query(&articles, &query).await,
        Err(DriverError::Unsupported(_))
    ));
}

#[tokio::test]
async fn a_scope_limits_every_query_and_write_of_its_source() {
    let driver = SqlDriver::on(database().await);
    let published = TableSource::named("posts")
        .scope(col("published").eq(true))
        .scope(col("views").gt(10));
    let mut query = TableQuery::new();
    query.sort_field = Some("id".into());
    let result = driver.query(&published, &query).await.unwrap();
    assert_eq!(ids(&result), [3]);
    assert_eq!(driver.count(&published, &query).await.unwrap(), 1);
    assert_eq!(
        driver
            .aggregate(&published, &query, Aggregate::Sum, "views")
            .await
            .unwrap(),
        json!(30)
    );
    // A row outside the scope is not found for an inline edit.
    let patch: Map<String, Value> = serde_json::from_value(json!({ "title": "T" })).unwrap();
    assert!(matches!(
        driver.update_row(&published, &json!(1), &patch).await,
        Err(DriverError::RecordNotFound { .. })
    ));
    driver
        .update_row(&published, &json!(3), &patch)
        .await
        .unwrap();
}

#[tokio::test]
async fn only_the_selected_columns_leave_the_database() {
    let connection = database().await;
    connection
        .query("create table users (id integer primary key, name text, password text)")
        .statement()
        .await
        .expect("create users");
    connection
        .table("users")
        .insert(
            Values::new()
                .set("id", 1)
                .set("name", "Ann")
                .set("password", "$2y$hash"),
        )
        .await
        .expect("seed users");
    let driver = SqlDriver::on(connection);
    let mut query = TableQuery::new();
    // A name that is no column (a link column) is ignored; the key always comes back.
    query.select = Some(vec!["name".into(), "profile".into()]);
    let rows = driver.query(&"users".into(), &query).await.unwrap().rows;
    assert_eq!(
        Value::Object(rows[0].clone()),
        json!({ "id": 1, "name": "Ann" })
    );
    // Without a selection every column is read, as validation lookups do.
    let all = driver
        .query(&"users".into(), &TableQuery::new())
        .await
        .unwrap()
        .rows;
    assert_eq!(all[0]["password"], json!("$2y$hash"));
}

/// What generated resource pages do: insert, find, update, trash and delete through the driver.
#[tokio::test]
async fn form_writes_round_trip() {
    let connection = database().await;
    connection
        .query(
            "create table notes (id integer primary key, title varchar(255) not null, \
             views integer not null, published_on date, created_at datetime, \
             updated_at datetime, deleted_at datetime)",
        )
        .statement()
        .await
        .expect("create notes");
    let driver = SqlDriver::on(connection);
    let form = |value: Value| value.as_object().cloned().expect("object");

    let id = driver
        .insert(
            "notes",
            &form(json!({ "title": "One", "views": "3", "published_on": "" })),
        )
        .await
        .expect("insert");
    let row = driver
        .find("notes", &json!(id))
        .await
        .unwrap()
        .expect("row");
    assert_eq!(row["title"], json!("One"));
    assert_eq!(row["views"], json!(3));
    assert_eq!(row["published_on"], Value::Null, "an empty date is NULL");
    assert!(row["created_at"].is_string() && row["updated_at"].is_string());

    driver
        .update(
            "notes",
            &json!(id.to_string()),
            &form(json!({ "title": "Two", "views": 4 })),
        )
        .await
        .expect("update");
    let row = driver
        .find("notes", &json!(id))
        .await
        .unwrap()
        .expect("row");
    assert_eq!(
        (row["title"].clone(), row["views"].clone()),
        (json!("Two"), json!(4))
    );

    let live = TableSource::named("notes").scope(laravel::db::col("deleted_at").is_null());
    assert_eq!(driver.trash(live.clone(), &[json!(id)]).await.unwrap(), 1);
    assert_eq!(
        driver.trash(live.clone(), &[json!(id)]).await.unwrap(),
        0,
        "already trashed"
    );
    assert!(driver.find(live, &json!(id)).await.unwrap().is_none());
    assert_eq!(driver.delete("notes", &[json!(id)]).await.unwrap(), 1);
    assert!(driver.find("notes", &json!(id)).await.unwrap().is_none());
    assert!(
        driver
            .insert(
                "notes",
                &form(json!({ "title": "x", "views": 1, "nope": 1 }))
            )
            .await
            .is_err(),
        "a column the table lacks is an error"
    );
}
