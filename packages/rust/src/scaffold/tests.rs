use super::inspect::struct_columns;
use super::resource::{add_to_panel, default_literal};
use super::*;

fn column(name: &str, kind: Kind) -> Column {
    Column::new(name, kind)
}

fn articles() -> Resource {
    let mut id = column("id", Kind::Integer);
    id.primary = true;
    let mut slug = column("slug", Kind::String);
    slug.unique = true;
    let mut body = column("body", Kind::Text);
    body.nullable = true;
    let mut views = column("views", Kind::Integer);
    views.default = Some("0".into());
    let mut category = column("category_id", Kind::Integer);
    category.nullable = true;
    category.foreign = Some(Foreign {
        table: "categories".into(),
        column: "id".into(),
        label: "name".into(),
    });
    Resource {
        model: "BlogPost".into(),
        table: "blog_posts".into(),
        columns: vec![
            id,
            column("title", Kind::String),
            slug,
            body,
            column("published", Kind::Boolean),
            views,
            column("meta", Kind::Json),
            category,
            column("created_at", Kind::DateTime),
            column("deleted_at", Kind::DateTime),
        ],
        group: Some("Content".into()),
        no_nav: false,
    }
}

#[test]
fn names_follow_the_model() {
    let n = articles().names();
    assert_eq!(n.module, "blog_posts");
    assert_eq!(n.path, "blog-posts");
    assert_eq!(n.param, "blog_post");
    assert_eq!(n.index, "BlogPostsIndexPage");
    assert_eq!(n.create, "BlogPostCreatePage");
    assert_eq!(n.edit, "BlogPostEditPage");
    assert_eq!(n.title, "Blog Posts");
    assert_eq!(n.one, "blog post");
}

#[test]
fn source_has_the_pages_fields_and_rules() {
    let src = articles().source();
    for expected in [
        "const TABLE: &str = \"blog_posts\";",
        "TableSource::named(TABLE).scope(col(\"deleted_at\").is_null())",
        "fn nav_group(&self) -> Option<&str> {\n        Some(\"Content\")",
        "\"blog-posts/{blog_post}/edit\"",
        "s.slug(\"slug\").label(\"Slug\").from_field(\"title\").required().max(255)",
        ".rules(format!(\"unique:blog_posts,slug{ignore}\").as_str())",
        "s.textarea(\"body\").label(\"Body\").nullable()",
        "s.boolean(\"published\").label(\"Published\")",
        "s.number(\"views\").label(\"Views\").integer().required()",
        "// meta (Json): no field generated",
        ".query(|_| db::table(\"categories\"))",
        ".rules(\"exists:categories,id\")",
        "\"views\": 0,",
        "SqlDriver::new().trash(source(), &[id])",
        ".action(\"delete_selected\")",
        "Column::new(\"published\").label(\"Published\").boolean().sortable()",
    ] {
        assert!(src.contains(expected), "missing {expected:?} in:\n{src}");
    }
    // Timestamps, soft deletes and JSON never reach the form's record.
    assert!(!src.contains("\"created_at\":"));
    assert!(!src.contains("\"deleted_at\":"));
    assert!(!src.contains("\"meta\":"));
}

#[test]
fn hard_delete_without_deleted_at() {
    let mut resource = articles();
    resource.columns.retain(|c| c.name != "deleted_at");
    let src = resource.source();
    assert!(src.contains("SqlDriver::new().delete(source(), &[id])"));
    assert!(src.contains("TableSource::named(TABLE)\n}"));
    assert!(!src.contains("col(\"deleted_at\")"));
}

#[test]
fn kinds_from_type_names() {
    assert_eq!(Kind::of("character varying(255)"), Kind::String);
    assert_eq!(Kind::of("varchar"), Kind::String);
    assert_eq!(Kind::of("text"), Kind::Text);
    assert_eq!(Kind::of("bigint"), Kind::Integer);
    assert_eq!(Kind::of("tinyint(1)"), Kind::Boolean);
    assert_eq!(Kind::of("numeric(8, 2)"), Kind::Decimal);
    assert_eq!(Kind::of("timestamp(0) without time zone"), Kind::DateTime);
    assert_eq!(Kind::of("jsonb"), Kind::Json);
    assert_eq!(Kind::of("uuid"), Kind::Other);
}

#[test]
fn defaults_become_form_values() {
    assert_eq!(default_literal(Kind::Integer, "'0'").as_deref(), Some("0"));
    assert_eq!(
        default_literal(Kind::Boolean, "false").as_deref(),
        Some("false")
    );
    assert_eq!(
        default_literal(Kind::Boolean, "'1'").as_deref(),
        Some("true")
    );
    assert_eq!(
        default_literal(Kind::String, "'draft'::character varying").as_deref(),
        Some("\"draft\"")
    );
    assert_eq!(default_literal(Kind::DateTime, "CURRENT_TIMESTAMP"), None);
    assert_eq!(default_literal(Kind::String, "gen_random_uuid()"), None);
}

#[test]
fn pages_join_the_panel_once() {
    let panel = "mod dashboard;\n\nuse std::sync::Arc;\n\npub fn pages() -> Vec<Arc<dyn Page>> {\n    vec![\n        Arc::new(dashboard::DashboardPage),\n        Arc::new(LoginPage::new()),\n    ]\n}\n";
    let resource = articles();
    let next = add_to_panel(panel, "blog_posts", &resource.page_items())
        .unwrap()
        .unwrap();
    assert!(
        next.starts_with("mod blog_posts;\nmod dashboard;\n"),
        "{next}"
    );
    assert!(next.contains(
        "        Arc::new(LoginPage::new()),\n        Arc::new(blog_posts::BlogPostsIndexPage),\n        Arc::new(blog_posts::BlogPostCreatePage),\n        Arc::new(blog_posts::BlogPostEditPage),\n    ]"
    ), "{next}");
    assert!(
        add_to_panel(&next, "blog_posts", &resource.page_items())
            .unwrap()
            .is_none()
    );

    let inline = "pub fn pages() -> Vec<Arc<dyn Page>> {\n    vec![Arc::new(a::A)]\n}\n";
    let next = add_to_panel(inline, "b", &["Arc::new(b::B)".into()])
        .unwrap()
        .unwrap();
    assert!(
        next.contains("vec![Arc::new(a::A), Arc::new(b::B),]"),
        "{next}"
    );

    assert!(add_to_panel("fn panel() {}", "b", &["Arc::new(b::B)".into()]).is_err());
}

#[test]
fn model_struct_is_the_fallback() {
    let src = "#[model]\npub struct Article {\n    pub id: u64,\n    pub title: String,\n    pub body: Option<String>,\n    pub published: bool,\n    pub category_id: Option<i64>,\n    #[serde(skip)]\n    pub secret: String,\n    pub created_at: Timestamp,\n}\n";
    let columns = struct_columns(src, "Article").unwrap();
    let names: Vec<&str> = columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "id",
            "title",
            "body",
            "published",
            "category_id",
            "created_at"
        ]
    );
    assert!(columns[0].primary);
    assert!(columns[2].nullable && columns[2].kind == Kind::String);
    assert_eq!(columns[4].foreign.as_ref().unwrap().table, "categories");
    assert_eq!(columns[5].kind, Kind::DateTime);
    assert!(struct_columns(src, "Post").is_none());
}
