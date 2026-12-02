//! Relation columns on `SqlDriver`: loading, sort, search and the relation read from models.

use laravel::config::database::{ConnectionConfig, Database};
use laravel::db::{AnyConnection, DatabaseManager, Values};
use laravel::model::{BelongsTo, model};
use serde_json::{Value, json};

use super::*;
use crate::dsl::Column;
use crate::server::relation::RelationLink;

#[model(table = "authors")]
pub struct Author {
    pub id: i64,
    pub name: String,
    pub password: String,
}

#[model(table = "articles")]
pub struct Article {
    pub id: i64,
    pub title: String,
    pub author_id: Option<i64>,

    #[belongs_to]
    pub author: BelongsTo<Option<Author>>,
}

async fn database() -> AnyConnection {
    let mut config = ConnectionConfig::new("sqlite::memory:");
    config.max_connections = 1;
    let connection = DatabaseManager::new(&Database::default(), ".")
        .connect(config)
        .expect("sqlite connection");
    for ddl in [
        "create table authors (id integer primary key, name text, password text, active boolean)",
        "create table articles (id integer primary key, title text, author_id integer)",
    ] {
        connection.query(ddl).statement().await.expect("create");
    }
    for (id, name, active) in [(1, "Zed", true), (2, "Ann", false)] {
        connection
            .table("authors")
            .insert(
                Values::new()
                    .set("id", id)
                    .set("name", name)
                    .set("password", "$2y$secret")
                    .set("active", active),
            )
            .await
            .expect("seed authors");
    }
    for (id, title, author) in [(1, "One", Some(1)), (2, "Two", Some(2)), (3, "Three", None)] {
        connection
            .table("articles")
            .insert(
                Values::new()
                    .set("id", id)
                    .set("title", title)
                    .set("author_id", author),
            )
            .await
            .expect("seed articles");
    }
    connection
}

fn author(column: &str) -> RelatedField {
    RelatedField::new(RelationLink::of(Article::author), column)
}

fn query_of(related: Vec<RelatedField>) -> TableQuery {
    let mut query = TableQuery::new();
    query.select = Some(
        ["id", "title"]
            .into_iter()
            .map(String::from)
            .chain(related.iter().map(|f| f.key().to_string()))
            .collect(),
    );
    query.related = related;
    query
}

fn ids(result: &QueryResult) -> Vec<i64> {
    result
        .rows
        .iter()
        .map(|r| r["id"].as_i64().unwrap())
        .collect()
}

#[test]
fn a_belongs_to_relation_is_read_from_the_models() {
    assert_eq!(
        RelationLink::of(Article::author),
        RelationLink::belongs_to("author", "authors", "author_id", "id")
    );
    let column = Column::related(Article::author, Author::name);
    assert_eq!(column.name, "author.name");
    assert_eq!(column.to_value()["name"], json!("author.name"));
}

#[test]
#[should_panic(expected = "a relation column is read-only")]
fn a_relation_column_cannot_be_made_editable() {
    let _ = Column::related(Article::author, Author::name).text_input();
}

#[test]
#[should_panic(expected = "Summary::sum() needs a column of the table's own source")]
fn a_relation_column_cannot_sum_in_sql() {
    let _ = Column::related(Article::author, Author::name).summarize([crate::dsl::Summary::sum()]);
}

#[tokio::test]
async fn the_page_loads_only_the_related_column() {
    let driver = SqlDriver::on(database().await);
    let mut query = query_of(vec![author("name"), author("active")]);
    query.sort_field = Some("id".into());
    let rows = driver.query(&"articles".into(), &query).await.unwrap().rows;
    assert_eq!(rows[0]["author.name"], json!("Zed"));
    assert_eq!(rows[1]["author.name"], json!("Ann"));
    assert_eq!(rows[2]["author.name"], Value::Null);
    // Related cells get their column's type, as the source's own cells do.
    assert_eq!(rows[1]["author.active"], json!(false));
    let text = serde_json::to_string(&rows).unwrap();
    assert!(!text.contains("secret"), "{text}");
    assert!(rows.iter().all(|row| !row.contains_key("password")));
    // A related value the caller doesn't select is not loaded.
    query.select = Some(vec!["title".into()]);
    let rows = driver.query(&"articles".into(), &query).await.unwrap().rows;
    assert!(!rows[0].contains_key("author.name"));
}

#[tokio::test]
async fn rows_sort_by_the_related_value() {
    let driver = SqlDriver::on(database().await);
    let mut query = query_of(vec![author("name")]);
    query.sort_field = Some("author.name".into());
    let asc = driver.query(&"articles".into(), &query).await.unwrap();
    // SQLite sorts NULL first.
    assert_eq!(ids(&asc), [3, 2, 1]);
    query.sort_dir = SortDir::Desc;
    let desc = driver.query(&"articles".into(), &query).await.unwrap();
    assert_eq!(ids(&desc), [1, 2, 3]);
}

#[tokio::test]
async fn search_and_clauses_match_the_related_value() {
    let driver = SqlDriver::on(database().await);
    let mut query = query_of(vec![author("name")]);
    query.search_fields = vec!["title".into(), "author.name".into()];
    query.search_text = Some("ann".into());
    let found = driver.query(&"articles".into(), &query).await.unwrap();
    assert_eq!(ids(&found), [2]);
    assert_eq!(driver.count(&"articles".into(), &query).await.unwrap(), 1);
    query.search_text = Some("o".into());
    assert_eq!(
        ids(&driver.query(&"articles".into(), &query).await.unwrap()),
        [1, 2]
    );

    let mut query = query_of(vec![author("name")]);
    query.clauses.push(Clause::Contains {
        field: "author.name".into(),
        text: "ZE".into(),
    });
    assert_eq!(
        ids(&driver.query(&"articles".into(), &query).await.unwrap()),
        [1]
    );
}

#[tokio::test]
async fn a_has_one_reads_the_row_holding_the_key() {
    let driver = SqlDriver::on(database().await);
    let article = RelatedField::new(
        RelationLink::has_one("article", "articles", "author_id", "id"),
        "title",
    );
    let mut query = query_of(vec![article]);
    query.select = Some(vec!["name".into(), "article.title".into()]);
    query.sort_field = Some("article.title".into());
    let rows = driver.query(&"authors".into(), &query).await.unwrap().rows;
    assert_eq!(rows[0]["name"], json!("Zed"));
    assert_eq!(rows[0]["article.title"], json!("One"));
    assert_eq!(rows[1]["article.title"], json!("Two"));
}

#[tokio::test]
async fn a_relation_outside_the_schema_is_rejected_before_sql() {
    let driver = SqlDriver::on(database().await);
    for field in [
        author("nope"),
        RelatedField::new(
            RelationLink::belongs_to("author", "authors", "writer_id", "id"),
            "name",
        ),
        RelatedField::new(
            RelationLink::belongs_to("author", "authors; drop table x", "author_id", "id"),
            "name",
        ),
    ] {
        let result = driver
            .query(&"articles".into(), &query_of(vec![field]))
            .await;
        assert!(
            matches!(
                result,
                Err(DriverError::Unsupported(_) | DriverError::UnknownSource(_))
            ),
            "{result:?}"
        );
    }
}

fn plan(sortable: &[&str], searchable: &[&str], related: Vec<RelatedField>) -> TablePlan {
    let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect();
    TablePlan {
        sortable: names(sortable),
        searchable: names(searchable),
        related,
    }
}

#[tokio::test]
async fn check_rejects_a_sort_or_search_the_source_cannot_run() {
    let driver = SqlDriver::on(database().await);
    let source: TableSource = "articles".into();
    let ok = plan(
        &["title", "author.name"],
        &["author.name"],
        vec![author("name")],
    );
    driver.check(&source, &ok).await.unwrap();

    // A computed column marked sortable: caught before any click.
    let computed = plan(&["full_title"], &[], Vec::new());
    let err = driver.check(&source, &computed).await.unwrap_err();
    assert!(err.to_string().contains("sorts by `full_title`"), "{err}");
    // A dotted name that is no relation column of the table.
    let dotted = plan(&[], &["author.name"], Vec::new());
    assert!(driver.check(&source, &dotted).await.is_err());
    // A relation column reading a column its table lacks.
    let missing = plan(&[], &[], vec![author("nope")]);
    assert!(driver.check(&source, &missing).await.is_err());
}
