//! The code `make:tbtop-resource` writes, from a table's columns. Pure: no database here.

use std::fmt::Write as _;

use laravel::str::Str;

/// A column's coarse type, which picks its form field and table cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A short string (`varchar`).
    String,
    /// Long text (`text`).
    Text,
    Integer,
    Float,
    Decimal,
    Boolean,
    Date,
    DateTime,
    Time,
    Json,
    /// Anything else (`uuid`, `blob`, ...): no field is generated.
    Other,
}

impl Kind {
    /// From a type name as the database reports it (`character varying(255)`, `bigint`,
    /// `tinyint(1)`, SQLite's declared `datetime`).
    pub fn of(type_name: &str) -> Self {
        let lower = type_name.trim().to_ascii_lowercase();
        if lower.starts_with("tinyint(1)") {
            return Self::Boolean;
        }
        let base = lower
            .split(|c: char| c == '(' || c.is_ascii_whitespace())
            .next()
            .unwrap_or_default();
        match base {
            "integer" | "int" | "bigint" | "smallint" | "tinyint" | "mediumint" | "int2"
            | "int4" | "int8" | "serial" | "bigserial" | "smallserial" | "year" => Self::Integer,
            "boolean" | "bool" => Self::Boolean,
            "real" | "double" | "float" | "float4" | "float8" => Self::Float,
            "numeric" | "decimal" | "money" => Self::Decimal,
            "json" | "jsonb" => Self::Json,
            "date" => Self::Date,
            "datetime" | "timestamp" | "timestamptz" => Self::DateTime,
            "time" | "timetz" => Self::Time,
            "text" | "mediumtext" | "longtext" | "tinytext" | "clob" => Self::Text,
            "varchar" | "character" | "char" | "nvarchar" | "nchar" | "string" | "citext" => {
                Self::String
            }
            _ => Self::Other,
        }
    }
}

/// The table a foreign key column points at, and the column its picker shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Foreign {
    pub table: String,
    pub column: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub kind: Kind,
    /// `varchar(n)`'s `n`.
    pub length: Option<u32>,
    pub nullable: bool,
    /// The default as a JSON literal for a new record's form (`0`, `"draft"`), when simple.
    pub default: Option<String>,
    pub primary: bool,
    pub unique: bool,
    pub foreign: Option<Foreign>,
}

impl Column {
    pub fn new(name: impl Into<String>, kind: Kind) -> Self {
        Self {
            name: name.into(),
            kind,
            length: None,
            nullable: false,
            default: None,
            primary: false,
            unique: false,
            foreign: None,
        }
    }
}

/// Columns the pages leave alone: the key, timestamps and secrets.
pub const SKIPPED: [&str; 6] = [
    "created_at",
    "updated_at",
    "deleted_at",
    "password",
    "remember_token",
    "email_verified_at",
];

/// What to write for one model.
#[derive(Debug, Clone)]
pub struct Resource {
    /// The model's name, as `Article` or `BlogPost`.
    pub model: String,
    pub table: String,
    pub columns: Vec<Column>,
    pub group: Option<String>,
    pub no_nav: bool,
}

/// The names the pages and files use.
pub struct Names {
    /// `blog_posts`: the module and file.
    pub module: String,
    /// `blog-posts`: the URL path.
    pub path: String,
    /// `blog_post`: the edit page's route parameter.
    pub param: String,
    /// `BlogPostsIndexPage`, `BlogPostCreatePage`, `BlogPostEditPage`.
    pub index: String,
    pub create: String,
    pub edit: String,
    /// `Blog Posts` (the list's title) and `blog post` (in messages).
    pub title: String,
    pub one: String,
    pub one_title: String,
    pub many: String,
}

impl Resource {
    pub fn names(&self) -> Names {
        let model = self.model.studly();
        let many = model.plural();
        let one_words = model.headline();
        Names {
            module: self.table.snake(),
            path: self.table.snake().replace('_', "-"),
            param: model.snake(),
            index: format!("{many}IndexPage"),
            create: format!("{model}CreatePage"),
            edit: format!("{model}EditPage"),
            title: many.headline(),
            one: lower_words(&one_words),
            one_title: one_words.clone(),
            many: lower_words(&many.headline()),
        }
    }

    /// The page constructors `pages()` gets, module-qualified.
    pub fn page_items(&self) -> Vec<String> {
        let n = self.names();
        [n.index, n.create, n.edit]
            .into_iter()
            .map(|page| format!("Arc::new({}::{page})", n.module))
            .collect()
    }

    fn soft_deletes(&self) -> bool {
        self.columns.iter().any(|c| c.name == "deleted_at")
    }

    /// The columns the form edits.
    fn form_columns(&self) -> impl Iterator<Item = &Column> {
        self.columns
            .iter()
            .filter(|c| !c.primary && !SKIPPED.contains(&c.name.as_str()))
    }

    fn key(&self) -> &str {
        self.columns
            .iter()
            .find(|c| c.primary)
            .map_or("id", |c| c.name.as_str())
    }

    /// The source file: the three pages, the shared form fields and a new record.
    pub fn source(&self) -> String {
        let n = self.names();
        let mut out = String::new();
        let uses_db = self.form_columns().any(|c| c.foreign.is_some());
        let soft = self.soft_deletes();
        let _ = write!(
            out,
            "//! {title}: the list, create and edit pages over the `{table}` table (written by\n\
             //! `make:tbtop-resource {model}`; yours to change).\n\n",
            title = n.title,
            table = self.table,
            model = self.model,
        );
        let db_use = match (uses_db, soft) {
            (true, true) => "use laravel::db::{self, col};\n",
            (true, false) => "use laravel::db;\n",
            (false, true) => "use laravel::db::col;\n",
            (false, false) => "",
        };
        out.push_str(db_use);
        out.push_str(
            "use serde_json::{Map, Value, json};\nuse tbtop_admin::prelude::*;\n\
             use tbtop_admin::server::{SqlDriver, TableSource};\n\n",
        );
        let _ = writeln!(
            out,
            "/// The table the pages read and write.\nconst TABLE: &str = \"{}\";\n",
            self.table
        );
        let key = self.key();
        if key == "id" {
            out.push_str(
                "/// The rows the pages show.\nfn source() -> TableSource {\n    TableSource::named(TABLE)",
            );
        } else {
            let _ = write!(
                out,
                "/// The rows the pages show.\nfn source() -> TableSource {{\n    TableSource::named(TABLE).key(\"{key}\")"
            );
        }
        if soft {
            out.push_str(".scope(col(\"deleted_at\").is_null())");
        }
        out.push_str("\n}\n\n");
        out.push_str(&self.index_page(&n));
        out.push_str(&self.create_page(&n));
        out.push_str(&self.edit_page(&n));
        out.push_str(&self.empty_record());
        out.push_str(&self.fields());
        out
    }

    /// `trash` (soft deletes) or `delete`, and the message's tail.
    fn remove(&self) -> (&'static str, &'static str, &'static str) {
        if self.soft_deletes() {
            ("trash", "It moves to the trash.", "They move to the trash.")
        } else {
            ("delete", "This cannot be undone.", "This cannot be undone.")
        }
    }

    fn index_page(&self, n: &Names) -> String {
        let key = self.key();
        let (remove, one_note, many_note) = self.remove();
        let mut nav = String::new();
        if let Some(group) = &self.group {
            let _ = write!(
                nav,
                "\n    fn nav_group(&self) -> Option<&str> {{\n        Some({group:?})\n    }}\n"
            );
        }
        if self.no_nav {
            nav.push_str("\n    fn in_nav(&self) -> bool {\n        false\n    }\n");
        }
        let columns = self
            .list_columns()
            .iter()
            .map(|c| format!("                {},\n", table_column(c)))
            .collect::<String>();
        let searchable = self
            .form_columns()
            .filter(|c| c.kind == Kind::String && c.foreign.is_none())
            .take(3)
            .map(|c| format!("{:?}", c.name))
            .collect::<Vec<_>>();
        let search = if searchable.is_empty() {
            String::new()
        } else {
            format!("\n            .searchable([{}])", searchable.join(", "))
        };
        format!(
            r#"pub struct {index};

#[async_trait]
impl Page for {index} {{
    fn path(&self) -> &str {{
        "{path}"
    }}

    fn title(&self) -> &str {{
        "{title}"
    }}
{nav}
    async fn structure(&self, s: &S) -> Result<Node, AdminError> {{
        let urls = s.ctx.clone();
        let edit_urls = s.ctx.clone();
        let table = s
            .table(TABLE)
            .source(source())
            .columns([
{columns}            ]){search}
            .default_sort("{key}", SortDir::Desc)
            .record_url(move |row| edit_url(&urls, row))
            .header_actions([s
                .action("create")
                .label("New {one}")
                .color(Color::Primary)
                .url({create}::url(&s.ctx, &[])?)])
            .row_actions([
                s.action("edit")
                    .label("Edit")
                    .icon("pencil")
                    .on_row(move |ctx: RowCtx| {{
                        let url = ctx.row.as_ref().map(|row| edit_url(&edit_urls, row));
                        async move {{
                            match url {{
                                Some(Value::String(url)) => Ok(Effects::new().redirect(url)),
                                _ => Err(AdminError::bad_request("This action needs a row.")),
                            }}
                        }}
                    }}),
                s.action("delete")
                    .label("Delete")
                    .icon("trash")
                    .color(Color::Danger)
                    .confirm("Delete {one}?", Some("{one_note}"))
                    .on_row(|ctx: RowCtx| async move {{
                        let id = ctx.row.as_ref().and_then(|row| row.get("{key}")).cloned();
                        let id = id.ok_or_else(|| AdminError::bad_request("This action needs a row."))?;
                        SqlDriver::new().{remove}(source(), &[id]).await?;
                        Ok(Effects::new().notify("{one_title} deleted").refresh_table(TABLE))
                    }}),
            ])
            .bulk_actions([s
                .action("delete_selected")
                .label("Delete selected")
                .color(Color::Danger)
                .confirm("Delete the selected {many}?", Some("{many_note}"))
                .on_selection(|ctx: SelectionCtx<Value>| async move {{
                    let count = SqlDriver::new().{remove}(source(), &ctx.selection).await?;
                    Ok(Effects::new()
                        .notify(format!("Deleted {{count}} {many}"))
                        .refresh_table(TABLE))
                }})]);
        Ok(s.stack((table,)))
    }}
}}

/// The edit page of a row, or null for a row without a key.
fn edit_url(urls: &RenderContext, row: &Map<String, Value>) -> Value {{
    row.get("{key}")
        .and_then(|id| {edit}::url(urls, &[("{param}", id)]).ok())
        .map_or(Value::Null, Value::String)
}}

"#,
            index = n.index,
            path = n.path,
            title = n.title,
            create = n.create,
            edit = n.edit,
            param = n.param,
            one = n.one,
            one_title = n.one_title,
            many = n.many,
        )
    }

    fn create_page(&self, n: &Names) -> String {
        format!(
            r#"pub struct {create};

#[async_trait]
impl Page for {create} {{
    fn path(&self) -> &str {{
        "{path}/new"
    }}

    fn title(&self) -> &str {{
        "New {one}"
    }}

    fn in_nav(&self) -> bool {{
        false
    }}

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {{
        let urls = s.ctx.clone();
        let mut children = fields(s, None);
        children.push(
            s.actions_row([
                s.action("save").label("Create").color(Color::Primary).submit(),
                s.action("cancel").label("Cancel").url({index}::url(&s.ctx, &[])?),
            ])
            .into(),
        );
        let form = s
            .form("{param}", children)
            .record(empty_record())
            .on_submit(move |ctx: FormSubmitCtx| {{
                let urls = urls.clone();
                async move {{
                    let id = SqlDriver::new().insert(source(), &ctx.data).await?;
                    Ok(Effects::new()
                        .notify("{one_title} created")
                        .redirect({edit}::url(&urls, &[("{param}", &id)])?))
                }}
            }});
        Ok(s.stack((form,)))
    }}
}}

"#,
            create = n.create,
            index = n.index,
            edit = n.edit,
            path = n.path,
            param = n.param,
            one = n.one,
            one_title = n.one_title,
        )
    }

    fn edit_page(&self, n: &Names) -> String {
        let (remove, one_note, _) = self.remove();
        format!(
            r#"pub struct {edit};

#[async_trait]
impl Page for {edit} {{
    fn path(&self) -> &str {{
        "{path}/{{{param}}}/edit"
    }}

    fn title(&self) -> &str {{
        "Edit {one}"
    }}

    fn in_nav(&self) -> bool {{
        false
    }}

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {{
        let id = json!(s.ctx.param("{param}").unwrap_or_default());
        let record = SqlDriver::new()
            .find(source(), &id)
            .await?
            .ok_or_else(|| AdminError::not_found("{one_title} not found."))?;
        let index = {index}::url(&s.ctx, &[])?;

        let (delete_id, delete_index) = (id.clone(), index.clone());
        let mut children = fields(s, Some(&id));
        children.push(
            s.actions_row([
                s.action("save").label("Save").color(Color::Primary).submit(),
                s.action("cancel").label("Cancel").url(index),
                s.action("delete")
                    .label("Delete")
                    .color(Color::Danger)
                    .confirm("Delete {one}?", Some("{one_note}"))
                    .on_click(move |_| {{
                        let (id, index) = (delete_id.clone(), delete_index.clone());
                        async move {{
                            SqlDriver::new().{remove}(source(), &[id]).await?;
                            Ok(Effects::new().notify("{one_title} deleted").redirect(index))
                        }}
                    }}),
            ])
            .into(),
        );
        let form = s
            .form("{param}", children)
            .record(record)
            .on_submit(move |ctx: FormSubmitCtx| {{
                let id = id.clone();
                async move {{
                    SqlDriver::new().update(source(), &id, &ctx.data).await?;
                    Ok(Effects::new().notify("Saved"))
                }}
            }});
        Ok(s.stack((form,)))
    }}
}}

"#,
            edit = n.edit,
            index = n.index,
            path = n.path,
            param = n.param,
            one = n.one,
            one_title = n.one_title,
        )
    }

    fn empty_record(&self) -> String {
        let values = self
            .form_columns()
            .filter(|c| field(c, &self.table, &self.columns).is_some())
            .map(|c| format!("        {:?}: {},\n", c.name, initial(c)))
            .collect::<String>();
        format!(
            "/// The form of a new row.\nfn empty_record() -> Value {{\n    json!({{\n{values}    }})\n}}\n\n"
        )
    }

    fn fields(&self) -> String {
        let mut body = String::new();
        let mut unique = false;
        for column in self.form_columns() {
            match field(column, &self.table, &self.columns) {
                Some(code) => {
                    unique |= column.unique;
                    let _ = writeln!(body, "        {code},");
                }
                None => {
                    let _ = writeln!(
                        body,
                        "        // {} ({:?}): no field generated; add one that fits the data.",
                        column.name, column.kind
                    );
                }
            }
        }
        let ignore = if unique {
            format!(
                "    // The edited row is not a duplicate of itself.\n    let ignore = id\n        .map(|id| format!(\",{{}},{key}\", id.as_str().map_or_else(|| id.to_string(), str::to_string)))\n        .unwrap_or_default();\n",
                key = self.key()
            )
        } else {
            "    let _ = id;\n".to_string()
        };
        format!(
            "/// The fields the create and edit forms share; `id` is the edited row's key.\n\
             fn fields(s: &S, id: Option<&Value>) -> Vec<FormChild> {{\n{ignore}    \
             tbtop_admin::form_children![s.section().schema((\n{body}    ))]\n}}\n"
        )
    }

    /// The id, then up to six short columns for the list.
    fn list_columns(&self) -> Vec<&Column> {
        let key = self.columns.iter().filter(|c| c.primary);
        let rest = self
            .form_columns()
            .filter(|c| !matches!(c.kind, Kind::Text | Kind::Json | Kind::Other))
            .take(6);
        key.chain(rest).collect()
    }
}

fn lower_words(words: &str) -> String {
    words.to_lowercase()
}

/// The column's label: `category_id` is "Category".
fn label(column: &Column) -> String {
    let name = column
        .name
        .strip_suffix("_id")
        .filter(|_| column.foreign.is_some())
        .unwrap_or(&column.name);
    let headline = name.headline();
    if headline == "Id" {
        return "ID".into();
    }
    // "Published At" reads as "Published at", as PHP's generator labels.
    let mut words = headline.split(' ');
    let first = words.next().unwrap_or_default().to_string();
    words.fold(first, |acc, word| format!("{acc} {}", word.to_lowercase()))
}

fn table_column(column: &Column) -> String {
    let base = format!("Column::new({:?}).label({:?})", column.name, label(column));
    let kind = match column.kind {
        Kind::Boolean => ".boolean()",
        Kind::Integer if column.foreign.is_none() && !column.primary => ".number()",
        Kind::Float => ".number()",
        Kind::Decimal => ".decimals(2)",
        Kind::Date => ".date(\"Y-m-d\")",
        Kind::DateTime => ".datetime(\"Y-m-d H:i\")",
        Kind::Time => ".time(\"H:i\")",
        _ => "",
    };
    format!("{base}{kind}.sortable()")
}

/// The form field of a column, or `None` when none fits its type.
fn field(column: &Column, table: &str, columns: &[Column]) -> Option<String> {
    let name = &column.name;
    let label = label(column);
    let mut code = if let Some(foreign) = &column.foreign {
        format!(
            "s.relation({name:?})\n            .label({label:?})\n            .query(|_| db::table({:?}))\n            .label_key({:?})\n            .searchable()",
            foreign.table, foreign.label
        )
    } else {
        match column.kind {
            Kind::String => string_field(column, columns),
            Kind::Text => format!("s.textarea({name:?}).label({label:?})"),
            Kind::Integer => format!("s.number({name:?}).label({label:?}).integer()"),
            Kind::Float => format!("s.number({name:?}).label({label:?})"),
            Kind::Decimal => format!("s.number({name:?}).label({label:?}).step(0.01)"),
            Kind::Boolean => format!("s.boolean({name:?}).label({label:?})"),
            Kind::Date => format!("s.date({name:?}).label({label:?})"),
            Kind::DateTime => format!("s.datetime({name:?}).label({label:?})"),
            Kind::Time => format!("s.time({name:?}).label({label:?})"),
            Kind::Json | Kind::Other => return None,
        }
    };
    if column.kind != Kind::Boolean {
        code.push_str(if column.nullable {
            ".nullable()"
        } else {
            ".required()"
        });
    }
    if column.kind == Kind::String && column.foreign.is_none() {
        let _ = write!(code, ".max({})", column.length.unwrap_or(255));
    }
    if let Some(foreign) = &column.foreign {
        let _ = write!(
            code,
            "\n            .rules(\"exists:{},{}\")",
            foreign.table, foreign.column
        );
    }
    if column.unique {
        let _ = write!(
            code,
            "\n            .rules(format!(\"unique:{table},{name}{{ignore}}\").as_str())"
        );
    }
    Some(code)
}

fn string_field(column: &Column, columns: &[Column]) -> String {
    let name = column.name.as_str();
    let label = label(column);
    let source = ["title", "name"]
        .into_iter()
        .find(|source| columns.iter().any(|c| c.name == *source));
    match (name, source) {
        ("slug", Some(source)) => {
            format!("s.slug({name:?}).label({label:?}).from_field({source:?})")
        }
        ("email", _) => format!("s.text({name:?}).label({label:?}).email()"),
        ("url" | "website", _) => format!("s.text({name:?}).label({label:?}).url()"),
        _ => format!("s.text({name:?}).label({label:?})"),
    }
}

/// A new record's value: the column's default when simple, else empty.
fn initial(column: &Column) -> String {
    if let Some(default) = &column.default {
        return default.clone();
    }
    if column.foreign.is_some() || column.nullable {
        return "null".into();
    }
    match column.kind {
        Kind::Boolean => "false".into(),
        Kind::String | Kind::Text => "\"\"".into(),
        _ => "null".into(),
    }
}

/// A default as the database reports it (`'draft'`, `0`, `'0'`, `CURRENT_TIMESTAMP`) as a JSON
/// literal for the form, or `None` when it is an expression.
pub fn default_literal(kind: Kind, raw: &str) -> Option<String> {
    let raw = raw.trim().trim_start_matches('(').trim_end_matches(')');
    let raw = raw.split("::").next().unwrap_or(raw);
    let unquoted = raw
        .strip_prefix('\'')
        .and_then(|r| r.strip_suffix('\''))
        .unwrap_or(raw);
    match kind {
        Kind::Boolean => match unquoted.to_ascii_lowercase().as_str() {
            "1" | "true" | "t" => Some("true".into()),
            "0" | "false" | "f" => Some("false".into()),
            _ => None,
        },
        Kind::Integer | Kind::Float | Kind::Decimal => {
            unquoted.parse::<f64>().ok().map(|_| unquoted.to_string())
        }
        Kind::String | Kind::Text if raw.starts_with('\'') => {
            Some(serde_json::Value::String(unquoted.replace("''", "'")).to_string())
        }
        _ => None,
    }
}

/// Adds `mod <module>;` and the pages to `src/admin/mod.rs`'s `pages()` list. `None` when
/// they are there already; an error names what is missing.
pub fn add_to_panel(src: &str, module: &str, items: &[String]) -> Result<Option<String>, String> {
    let mod_line = format!("mod {module};");
    let has_mod = src.lines().any(|line| line.trim() == mod_line);
    let missing: Vec<&String> = items
        .iter()
        .filter(|item| !src.contains(item.as_str()))
        .collect();
    if has_mod && missing.is_empty() {
        return Ok(None);
    }
    let mut next = src.to_string();
    if !missing.is_empty() {
        insert_page_items(&mut next, &missing)?;
    }
    if !has_mod {
        next = insert_mod_line(&next, mod_line);
    }
    Ok(Some(next))
}

/// Appends `missing` to the `vec![..]` that `fn pages()` returns, one per line when the
/// list's closing bracket has its own line, else inline after its last item.
fn insert_page_items(next: &mut String, missing: &[&String]) -> Result<(), String> {
    let start = next
        .find("fn pages()")
        .ok_or("no `fn pages()` in the panel module")?;
    let open = start
        + next[start..]
            .find("vec![")
            .ok_or("`fn pages()` does not return a `vec![..]`")?
        + "vec![".len();
    let close = open + matching_bracket(&next[open..]).ok_or("unclosed `vec![` in `fn pages()`")?;
    // Before the closing bracket's line, indented as the list's items.
    let line_start = next[..close].rfind('\n').map_or(close, |i| i + 1);
    let inline = next[line_start..close].trim().is_empty();
    let mut insert = String::new();
    if inline {
        let indent = &next[line_start..close];
        for item in missing {
            let _ = writeln!(insert, "{indent}    {item},");
        }
        next.insert_str(line_start, &insert);
    } else {
        let before = next[open..close].trim_end();
        let comma = if before.is_empty() || before.ends_with(',') {
            ""
        } else {
            ","
        };
        for item in missing {
            let _ = write!(insert, " {item},");
        }
        next.insert_str(
            open + next[open..close].trim_end().len(),
            &format!("{comma}{insert}"),
        );
    }
    Ok(())
}

/// `src` with `mod_line` before its first `mod` declaration, or at the top when it has none.
fn insert_mod_line(src: &str, mod_line: String) -> String {
    let lines: Vec<&str> = src.lines().collect();
    let at = lines
        .iter()
        .position(|line| line.starts_with("mod ") || line.starts_with("pub mod "))
        .unwrap_or(0);
    let mut lines: Vec<String> = lines.into_iter().map(str::to_string).collect();
    lines.insert(at, mod_line);
    lines.join("\n") + "\n"
}

/// The offset of the `]` that closes a list starting at `src[0]`.
fn matching_bracket(src: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (i, c) in src.char_indices() {
        if in_string {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' if depth == 0 => return (c == ']').then_some(i),
            ']' | ')' | '}' => depth -= 1,
            _ => {}
        }
    }
    None
}
