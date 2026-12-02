use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value, json};
use tbtop_admin::DriverError;
use tbtop_admin::dsl::SortDir;
use tbtop_admin::server::{
    Aggregate, Clause, QueryDriver, QueryResult, TableQuery, aggregate_in_memory,
};

/// SQLite-backed store for the blog demo (`authors` + `posts`), also implementing [`QueryDriver`].
#[derive(Clone)]
pub struct BlogStore {
    conn: Arc<Mutex<Connection>>,
}

impl BlogStore {
    /// Opens (or creates) the SQLite database file, runs migrations, and seeds demo posts if empty.
    pub fn open(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path).expect("failed to open SQLite database");
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS authors (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL,
                 email TEXT NOT NULL UNIQUE
             );
             CREATE TABLE IF NOT EXISTS posts (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 title TEXT NOT NULL,
                 intro TEXT NOT NULL DEFAULT '',
                 slug TEXT NOT NULL UNIQUE,
                 body_json TEXT NOT NULL DEFAULT '{}',
                 status TEXT NOT NULL DEFAULT 'draft',
                 published INTEGER NOT NULL DEFAULT 0,
                 published_at TEXT,
                 views INTEGER NOT NULL DEFAULT 0,
                 amount INTEGER NOT NULL DEFAULT 0,
                 author_id INTEGER,
                 sections_json TEXT NOT NULL DEFAULT '[]',
                 sort_order INTEGER NOT NULL DEFAULT 0,
                 created_at TEXT NOT NULL DEFAULT (datetime('now'))
             );",
        )
        .expect("failed to migrate SQLite schema");

        let store = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        store.seed_if_empty();
        store
    }

    pub fn default_path() -> PathBuf {
        if let Ok(p) = std::env::var("TBTOP_DEMO_DB")
            && !p.trim().is_empty()
        {
            return PathBuf::from(p);
        }
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("database/demo.sqlite")
    }

    fn seed_if_empty(&self) {
        let conn = self.conn.lock().expect("sqlite lock");
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM posts", [], |r| r.get(0))
            .unwrap_or(0);
        if count > 0 {
            return;
        }

        let _ = conn.execute(
            "INSERT OR IGNORE INTO authors (id, name, email) VALUES (1, 'Max Boiko', 'max@divotek.dev'), (2, 'Elena Koval', 'elena@divotek.dev')",
            [],
        );

        let seed_posts = [
            (
                "Welcome to Tabletop on Laravel for Rust",
                "Contract-first admin panels written in Rust and rendered over Inertia v3.",
                "welcome-laravel-rust",
                lexical_doc(
                    "Tabletop Admin lets you author full admin panels in a typed Rust DSL while reusing @tbtop/inertia-admin on the client.",
                ),
                "published",
                1_i64,
                Some("2026-12-01"),
                1420_i64,
                4900_i64,
                1_i64,
                json!([
                    { "heading": "Zero-boilerplate DSL", "body": "Compose pages, forms, and tables with IntoNodes and IntoFormChildren.", "type": "text", "url": "" },
                    { "heading": "Wire contract", "body": "100% byte-equal kitchen-sink parity with PHP.", "type": "link", "url": "https://github.com/DiVotek/tbtop" }
                ]),
                1_i64,
            ),
            (
                "Contract-first DSL parity",
                "One JSON Schema and kitchen-sink fixture shared across PHP, Node, and Rust.",
                "contract-first-dsl",
                lexical_doc(
                    "Every field kind, layout primitive, table column, and effect matches the shared wire grammar so the React client never knows which backend is serving.",
                ),
                "published",
                1_i64,
                Some("2026-12-01"),
                890_i64,
                2500_i64,
                2_i64,
                json!([
                    { "heading": "All 26 field kinds", "body": "Validated against structure.schema.json in CI.", "type": "text", "url": "" }
                ]),
                2_i64,
            ),
            (
                "Draft release notes",
                "Upcoming improvements to SQLite queries, style presets, and CRUD actions.",
                "draft-release-notes",
                lexical_doc(
                    "This draft tracks the remaining polish items before tagging the first Rust release.",
                ),
                "draft",
                0_i64,
                None,
                42_i64,
                0_i64,
                1_i64,
                json!([]),
                3_i64,
            ),
        ];

        for (
            title,
            intro,
            slug,
            body,
            status,
            published,
            published_at,
            views,
            amount,
            author_id,
            sections,
            sort_order,
        ) in seed_posts
        {
            let _ = conn.execute(
                "INSERT INTO posts (title, intro, slug, body_json, status, published, published_at, views, amount, author_id, sections_json, sort_order)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    title,
                    intro,
                    slug,
                    body.to_string(),
                    status,
                    published,
                    published_at,
                    views,
                    amount,
                    author_id,
                    sections.to_string(),
                    sort_order,
                ],
            );
        }
    }

    pub fn list_authors(&self) -> Vec<(i64, String)> {
        let conn = self.conn.lock().expect("sqlite lock");
        let mut stmt = conn
            .prepare("SELECT id, name FROM authors ORDER BY name ASC")
            .expect("prepare authors");
        stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
            .expect("query authors")
            .filter_map(Result::ok)
            .collect()
    }

    pub fn create_author(&self, name: &str) -> (i64, String) {
        let conn = self.conn.lock().expect("sqlite lock");
        let slug = name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>();
        let email = format!("{slug}@demo.local");
        let _ = conn.execute(
            "INSERT OR IGNORE INTO authors (name, email) VALUES (?1, ?2)",
            params![name, email],
        );
        let id: i64 = conn
            .query_row(
                "SELECT id FROM authors WHERE email = ?1",
                params![email],
                |r| r.get(0),
            )
            .unwrap_or(1);
        (id, name.to_string())
    }

    pub fn all_posts(&self) -> Vec<Map<String, Value>> {
        let conn = self.conn.lock().expect("sqlite lock");
        let mut stmt = conn
            .prepare(
                "SELECT p.id, p.title, p.intro, p.slug, p.body_json, p.status, p.published,
                        p.published_at, p.views, p.amount, p.author_id, a.name, p.sections_json, p.sort_order
                 FROM posts p
                 LEFT JOIN authors a ON a.id = p.author_id
                 ORDER BY p.sort_order ASC, p.id DESC",
            )
            .expect("prepare posts");
        stmt.query_map([], row_from_sqlite)
            .expect("query posts")
            .filter_map(Result::ok)
            .collect()
    }

    pub fn count_posts(&self) -> usize {
        let conn = self.conn.lock().expect("sqlite lock");
        conn.query_row("SELECT COUNT(*) FROM posts", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as usize
    }

    pub fn find_post(&self, id: i64) -> Option<Map<String, Value>> {
        let conn = self.conn.lock().expect("sqlite lock");
        conn.query_row(
            "SELECT p.id, p.title, p.intro, p.slug, p.body_json, p.status, p.published,
                    p.published_at, p.views, p.amount, p.author_id, a.name, p.sections_json, p.sort_order
             FROM posts p
             LEFT JOIN authors a ON a.id = p.author_id
             WHERE p.id = ?1",
            params![id],
            row_from_sqlite,
        )
        .optional()
        .ok()
        .flatten()
    }

    pub fn create_post(&self, data: &Map<String, Value>) -> i64 {
        let conn = self.conn.lock().expect("sqlite lock");
        let title = str_field(data, "title", "Untitled");
        let intro = str_field(data, "intro", "");
        let base_slug = str_field(data, "slug", "post");
        let slug = unique_slug(&conn, &base_slug, None);
        let published = bool_field(data, "published")
            || data.get("status").and_then(Value::as_str) == Some("published");
        let status = data
            .get("status")
            .and_then(Value::as_str)
            .map(String::from)
            .unwrap_or_else(|| if published { "published" } else { "draft" }.into());
        let published_at = data
            .get("published_at")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .or_else(|| {
                if published {
                    Some("2026-12-02".into())
                } else {
                    None
                }
            });
        let views = int_field(data, "views", 0);
        let amount = int_field(data, "amount", 0);
        let author_id = opt_int_field(data, "author_id");
        let body_json = data
            .get("body")
            .filter(|v| !v.is_null())
            .map(|v| v.to_string())
            .unwrap_or_else(|| lexical_doc("").to_string());
        let sections_json = data
            .get("sections")
            .filter(|v| v.is_array())
            .map(|v| v.to_string())
            .unwrap_or_else(|| "[]".into());
        let next_order: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM posts",
                [],
                |r| r.get(0),
            )
            .unwrap_or(1);

        conn.execute(
            "INSERT INTO posts (title, intro, slug, body_json, status, published, published_at, views, amount, author_id, sections_json, sort_order)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                title,
                intro,
                slug,
                body_json,
                status,
                i64::from(published),
                published_at,
                views,
                amount,
                author_id,
                sections_json,
                next_order,
            ],
        )
        .expect("insert post");
        conn.last_insert_rowid()
    }

    pub fn update_post(&self, id: i64, data: &Map<String, Value>) {
        let conn = self.conn.lock().expect("sqlite lock");
        let existing = conn
            .query_row(
                "SELECT p.id, p.title, p.intro, p.slug, p.body_json, p.status, p.published,
                        p.published_at, p.views, p.amount, p.author_id, a.name, p.sections_json, p.sort_order
                 FROM posts p LEFT JOIN authors a ON a.id = p.author_id WHERE p.id = ?1",
                params![id],
                row_from_sqlite,
            )
            .optional()
            .ok()
            .flatten();
        let Some(mut cur) = existing else { return };
        for (k, v) in data {
            cur.insert(k.clone(), v.clone());
        }

        let title = str_field(&cur, "title", "Untitled");
        let intro = str_field(&cur, "intro", "");
        let raw_slug = str_field(&cur, "slug", "post");
        let slug = unique_slug(&conn, &raw_slug, Some(id));
        let published = bool_field(&cur, "published");
        let status = if data.contains_key("published") && !data.contains_key("status") {
            if published { "published" } else { "draft" }.to_string()
        } else {
            str_field(
                &cur,
                "status",
                if published { "published" } else { "draft" },
            )
        };
        let published_flag = if data.contains_key("status") && !data.contains_key("published") {
            status == "published"
        } else {
            published
        };
        let published_at = cur
            .get("published_at")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let views = int_field(&cur, "views", 0);
        let amount = int_field(&cur, "amount", 0);
        let author_id = opt_int_field(&cur, "author_id");
        let body_json = cur
            .get("body")
            .filter(|v| !v.is_null())
            .map(|v| v.to_string())
            .unwrap_or_else(|| lexical_doc("").to_string());
        let sections_json = cur
            .get("sections")
            .filter(|v| v.is_array())
            .map(|v| v.to_string())
            .unwrap_or_else(|| "[]".into());

        let _ = conn.execute(
            "UPDATE posts
             SET title = ?1, intro = ?2, slug = ?3, body_json = ?4, status = ?5,
                 published = ?6, published_at = ?7, views = ?8, amount = ?9,
                 author_id = ?10, sections_json = ?11
             WHERE id = ?12",
            params![
                title,
                intro,
                slug,
                body_json,
                status,
                i64::from(published_flag),
                published_at,
                views,
                amount,
                author_id,
                sections_json,
                id,
            ],
        );
    }

    pub fn duplicate_post(&self, id: i64) -> Option<i64> {
        let mut post = self.find_post(id)?;
        let title = str_field(&post, "title", "Post");
        let slug = str_field(&post, "slug", "post");
        post.insert("title".into(), json!(format!("{title} (copy)")));
        post.insert("slug".into(), json!(format!("{slug}-copy")));
        post.insert("status".into(), json!("draft"));
        post.insert("published".into(), json!(false));
        post.insert("published_at".into(), Value::Null);
        Some(self.create_post(&post))
    }

    pub fn delete_posts(&self, ids: &[Value]) -> usize {
        let conn = self.conn.lock().expect("sqlite lock");
        let mut deleted = 0;
        for id in ids {
            if let Some(n) = value_as_i64(id) {
                deleted += conn
                    .execute("DELETE FROM posts WHERE id = ?1", params![n])
                    .unwrap_or(0);
            }
        }
        deleted
    }
}

#[async_trait]
impl QueryDriver for BlogStore {
    async fn query(&self, _table: &str, q: &TableQuery) -> Result<QueryResult, DriverError> {
        let mut rows = self.all_posts();

        // Filter clauses
        for clause in &q.clauses {
            rows.retain(|r| matches_clause(r, clause));
        }

        // Table-wide search
        if let Some(ref text) = q.search_text
            && !text.trim().is_empty()
        {
            let needle = text.to_lowercase();
            let fields = if q.search_fields.is_empty() {
                vec!["title".into(), "slug".into(), "intro".into()]
            } else {
                q.search_fields.clone()
            };
            rows.retain(|r| {
                fields.iter().any(|f| {
                    r.get(f)
                        .map(value_to_search_string)
                        .map(|s| s.to_lowercase().contains(&needle))
                        .unwrap_or(false)
                })
            });
        }

        // Sort
        if let Some(ref field) = q.sort_field {
            let desc = q.sort_dir == SortDir::Desc;
            rows.sort_by(|a, b| {
                let ord = cmp_values(a.get(field), b.get(field));
                if desc { ord.reverse() } else { ord }
            });
        }

        let total = rows.len();

        let page = q.page.max(1);
        let per_page = q.per_page.max(1);
        let start = (page - 1) * per_page;
        let paged = rows.into_iter().skip(start).take(per_page).collect();

        Ok(QueryResult { rows: paged, total })
    }

    async fn update_row(
        &self,
        _table: &str,
        key: &Value,
        patch: &Map<String, Value>,
    ) -> Result<(), DriverError> {
        let id = value_as_i64(key).ok_or_else(|| DriverError::record_not_found("posts", key))?;
        self.update_post(id, patch);
        Ok(())
    }

    async fn reorder(
        &self,
        _table: &str,
        _order_column: &str,
        ordered_keys: &[Value],
    ) -> Result<(), DriverError> {
        let conn = self.conn.lock().expect("sqlite lock");
        for (idx, k) in ordered_keys.iter().enumerate() {
            if let Some(id) = value_as_i64(k) {
                conn.execute(
                    "UPDATE posts SET sort_order = ?1 WHERE id = ?2",
                    params![idx as i64 + 1, id],
                )
                .map_err(DriverError::backend)?;
            }
        }
        Ok(())
    }

    async fn aggregate(
        &self,
        table: &str,
        q: &TableQuery,
        func: Aggregate,
        field: &str,
    ) -> Result<Value, DriverError> {
        // The demo table is small and filtered in memory anyway.
        aggregate_in_memory(self, table, q, func, field).await
    }
}

fn row_from_sqlite(r: &rusqlite::Row<'_>) -> rusqlite::Result<Map<String, Value>> {
    let mut m = Map::new();
    let id: i64 = r.get(0)?;
    let title: String = r.get(1)?;
    let intro: String = r.get(2)?;
    let slug: String = r.get(3)?;
    let body_json: String = r.get(4)?;
    let status: String = r.get(5)?;
    let published: i64 = r.get(6)?;
    let published_at: Option<String> = r.get(7)?;
    let views: i64 = r.get(8)?;
    let amount: i64 = r.get(9)?;
    let author_id: Option<i64> = r.get(10)?;
    let author_name: Option<String> = r.get(11)?;
    let sections_json: String = r.get(12)?;
    let sort_order: i64 = r.get(13)?;

    m.insert("id".into(), json!(id));
    m.insert("title".into(), json!(title));
    m.insert("intro".into(), json!(intro));
    m.insert("slug".into(), json!(slug));
    m.insert(
        "body".into(),
        serde_json::from_str(&body_json).unwrap_or_else(|_| lexical_doc("")),
    );
    m.insert("status".into(), json!(status));
    m.insert("published".into(), json!(published != 0));
    m.insert(
        "published_at".into(),
        published_at.map(Value::String).unwrap_or(Value::Null),
    );
    m.insert("views".into(), json!(views));
    m.insert("amount".into(), json!(amount));
    m.insert(
        "author_id".into(),
        author_id
            .map(|id| Value::String(id.to_string()))
            .unwrap_or(Value::Null),
    );
    m.insert(
        "author".into(),
        author_name.map(Value::String).unwrap_or(Value::Null),
    );
    m.insert(
        "sections".into(),
        serde_json::from_str(&sections_json).unwrap_or_else(|_| json!([])),
    );
    m.insert("sort_order".into(), json!(sort_order));
    Ok(m)
}

pub fn lexical_doc(text: &str) -> Value {
    let children = if text.is_empty() {
        vec![]
    } else {
        vec![json!({
            "detail": 0,
            "format": 0,
            "mode": "normal",
            "style": "",
            "text": text,
            "type": "text",
            "version": 1
        })]
    };
    json!({
        "root": {
            "children": [{
                "children": children,
                "direction": "ltr",
                "format": "",
                "indent": 0,
                "type": "paragraph",
                "version": 1
            }],
            "direction": "ltr",
            "format": "",
            "indent": 0,
            "type": "root",
            "version": 1
        }
    })
}

fn unique_slug(conn: &Connection, base: &str, ignore_id: Option<i64>) -> String {
    let mut candidate = base.to_string();
    let mut suffix = 2_u32;
    loop {
        let taken: i64 = match ignore_id {
            Some(id) => conn
                .query_row(
                    "SELECT COUNT(*) FROM posts WHERE slug = ?1 AND id != ?2",
                    params![candidate, id],
                    |r| r.get(0),
                )
                .unwrap_or(0),
            None => conn
                .query_row(
                    "SELECT COUNT(*) FROM posts WHERE slug = ?1",
                    params![candidate],
                    |r| r.get(0),
                )
                .unwrap_or(0),
        };
        if taken == 0 {
            return candidate;
        }
        candidate = format!("{base}-{suffix}");
        suffix += 1;
    }
}

fn str_field(map: &Map<String, Value>, key: &str, default: &str) -> String {
    map.get(key)
        .and_then(Value::as_str)
        .map(String::from)
        .unwrap_or_else(|| default.into())
}

fn bool_field(map: &Map<String, Value>, key: &str) -> bool {
    match map.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(Value::String(s)) => matches!(s.as_str(), "true" | "1" | "yes"),
        _ => false,
    }
}

fn int_field(map: &Map<String, Value>, key: &str, default: i64) -> i64 {
    map.get(key).and_then(value_as_i64).unwrap_or(default)
}

fn opt_int_field(map: &Map<String, Value>, key: &str) -> Option<i64> {
    map.get(key).and_then(value_as_i64)
}

fn value_as_i64(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

fn value_to_search_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

fn matches_clause(row: &Map<String, Value>, clause: &Clause) -> bool {
    match clause {
        Clause::Eq { field, value } => row.get(field) == Some(value),
        Clause::In { field, values } => row.get(field).map(|v| values.contains(v)).unwrap_or(false),
        Clause::Contains { field, text } => row
            .get(field)
            .map(value_to_search_string)
            .map(|s| s.to_lowercase().contains(&text.to_lowercase()))
            .unwrap_or(false),
        Clause::Gte { field, value } => {
            cmp_values(row.get(field), Some(value)) != std::cmp::Ordering::Less
        }
        Clause::Lte { field, value } => {
            cmp_values(row.get(field), Some(value)) != std::cmp::Ordering::Greater
        }
    }
}

fn cmp_values(a: Option<&Value>, b: Option<&Value>) -> std::cmp::Ordering {
    match (a, b) {
        (Some(Value::Number(x)), Some(Value::Number(y))) => x
            .as_f64()
            .partial_cmp(&y.as_f64())
            .unwrap_or(std::cmp::Ordering::Equal),
        (Some(Value::String(x)), Some(Value::String(y))) => x.cmp(y),
        (Some(Value::Bool(x)), Some(Value::Bool(y))) => x.cmp(y),
        (None | Some(Value::Null), None | Some(Value::Null)) => std::cmp::Ordering::Equal,
        (None | Some(Value::Null), _) => std::cmp::Ordering::Greater,
        (_, None | Some(Value::Null)) => std::cmp::Ordering::Less,
        _ => std::cmp::Ordering::Equal,
    }
}
