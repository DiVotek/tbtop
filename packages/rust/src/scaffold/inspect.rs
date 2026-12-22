//! A table's columns for the generator: from the database, or from the model's struct when
//! the table does not exist yet.

use std::path::Path;

use laravel::db::Connection;

use super::resource::{Column, Foreign, Kind, default_literal};

/// The columns of `table`, its key, unique columns and foreign keys, read from the database.
/// `None` when the table does not exist.
pub async fn table_columns(
    connection: &Connection,
    table: &str,
) -> laravel::Result<Option<Vec<Column>>> {
    if !connection.schema().has_table(table).await? {
        return Ok(None);
    }
    let found = connection.schema().columns(table).await?;
    let indexes = connection.schema().indexes(table).await?;
    let foreign_keys = connection.schema().foreign_keys(table).await?;
    let single = |unique: bool, primary: bool| {
        indexes
            .iter()
            .filter(move |index| {
                index.columns.len() == 1 && index.unique == unique && index.primary == primary
            })
            .map(|index| index.columns[0].clone())
            .collect::<Vec<_>>()
    };
    let primary = single(true, true);
    let unique = single(true, false);
    let mut columns = Vec::with_capacity(found.len());
    for info in found {
        let kind = Kind::of(&info.type_name);
        let mut column = Column::new(&info.name, kind);
        column.length = length(&info.type_name);
        column.nullable = info.nullable;
        column.default = info
            .default
            .as_deref()
            .and_then(|raw| default_literal(kind, raw));
        column.primary = primary.contains(&info.name) || (primary.is_empty() && info.name == "id");
        column.unique = unique.contains(&info.name);
        if let Some(fk) = foreign_keys
            .iter()
            .find(|fk| fk.columns.len() == 1 && fk.columns[0] == info.name)
        {
            let label = label_column(connection, &fk.foreign_table).await?;
            column.foreign = Some(Foreign {
                table: fk.foreign_table.clone(),
                column: fk
                    .foreign_columns
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "id".into()),
                label,
            });
        }
        columns.push(column);
    }
    Ok(Some(columns))
}

/// The column a picker over `table` shows: `name`, `title`, `label` or `email`, else `id`.
async fn label_column(connection: &Connection, table: &str) -> laravel::Result<String> {
    let columns = connection.schema().columns(table).await?;
    Ok(["name", "title", "label", "email"]
        .into_iter()
        .find(|candidate| columns.iter().any(|c| c.name == *candidate))
        .unwrap_or("id")
        .to_string())
}

/// `varchar(120)`'s 120.
fn length(type_name: &str) -> Option<u32> {
    let inner = type_name.split_once('(')?.1.split_once(')')?.0;
    if inner.contains(',') {
        return None;
    }
    inner.trim().parse().ok()
}

/// The columns of a `#[model]` struct in `src/models` named `model`, for a table that does not
/// exist yet. Fields read as `name: Type`; `Option<..>` is nullable, a `*_id` integer whose
/// name matches a model is a picker over that model's table.
pub fn model_columns(dir: &Path, model: &str) -> Option<Vec<Column>> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.filter_map(Result::ok) {
        let Ok(src) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        if let Some(columns) = struct_columns(&src, model) {
            return Some(columns);
        }
    }
    None
}

/// The fields of `pub struct <model> { .. }` in `src`.
pub fn struct_columns(src: &str, model: &str) -> Option<Vec<Column>> {
    let header = format!("struct {model} {{");
    let start = src.find(&header)? + header.len();
    let body = &src[start..start + src[start..].find("\n}")?];
    let mut columns = Vec::new();
    let mut skip_next = false;
    for line in body.lines().map(str::trim) {
        if line.starts_with("#[serde(skip") || line.starts_with("#[model(skip") {
            skip_next = true;
            continue;
        }
        let Some((name, ty)) = line.strip_prefix("pub ").unwrap_or(line).split_once(':') else {
            continue;
        };
        if line.starts_with("//") || line.starts_with('#') {
            continue;
        }
        if std::mem::take(&mut skip_next) {
            continue;
        }
        let name = name.trim();
        let ty = ty.trim().trim_end_matches(',').trim();
        let (nullable, ty) = match ty.strip_prefix("Option<").and_then(|t| t.strip_suffix('>')) {
            Some(inner) => (true, inner.trim()),
            None => (false, ty),
        };
        let kind = rust_kind(ty);
        let mut column = Column::new(name, kind);
        column.nullable = nullable;
        column.primary = name == "id";
        if let Some(stem) = name.strip_suffix("_id")
            && kind == Kind::Integer
        {
            use laravel::str::Str;
            column.foreign = Some(Foreign {
                table: stem.plural(),
                column: "id".into(),
                label: "name".into(),
            });
        }
        columns.push(column);
    }
    (!columns.is_empty()).then_some(columns)
}

fn rust_kind(ty: &str) -> Kind {
    let last = ty.rsplit("::").next().unwrap_or(ty);
    match last {
        "String" | "str" | "&str" => Kind::String,
        "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "isize" | "usize" => {
            Kind::Integer
        }
        "f32" | "f64" => Kind::Float,
        "Decimal" => Kind::Decimal,
        "bool" => Kind::Boolean,
        "Date" | "NaiveDate" => Kind::Date,
        "Timestamp" | "DateTime" | "NaiveDateTime" | "Zoned" => Kind::DateTime,
        "Time" | "NaiveTime" => Kind::Time,
        "Value" | "Json" => Kind::Json,
        _ if last.starts_with("Json<") || last.starts_with("Vec<") => Kind::Json,
        _ => Kind::Other,
    }
}
