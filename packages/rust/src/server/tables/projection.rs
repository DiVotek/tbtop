//! Rows as the client receives them (PHP's `ColumnProjection`): an allowlist of the record
//! key and the visible declared columns, formatted on the server, never the whole row.

use serde_json::{Map, Value};

use crate::dsl::table::Row;
use crate::dsl::{Column, TableBuilder, kind_format};

/// What projecting a table's rows needs beyond the table: the record key column and the
/// content locale translatable columns read.
pub(crate) struct Projection<'a> {
    pub table: &'a TableBuilder,
    pub key: &'a str,
    pub locale: &'a str,
}

impl Projection<'_> {
    /// Each row as the client receives it.
    pub(crate) fn rows(&self, rows: &[Row]) -> Vec<Row> {
        rows.iter().map(|row| self.row(row)).collect()
    }

    /// The key (also as `_key`), each visible value column, the group column, then
    /// `_recordUrl`, `_tooltips` and `_descriptions`.
    pub(crate) fn row(&self, row: &Row) -> Row {
        let mut out = Map::new();
        if let Some(key) = row.get(self.key).filter(|k| !k.is_null()) {
            out.insert(self.key.to_string(), key.clone());
            out.insert("_key".into(), key.clone());
        }
        for col in self.table.value_columns() {
            let value = match col.link_fn {
                Some(ref link) => link(row),
                None => self.value(col, row),
            };
            out.insert(col.name.clone(), value);
        }
        // `groups()` may name an undeclared or hidden column: the client partitions by it.
        if let Some(group) = self.table.groups_column()
            && out.get(group).is_none_or(Value::is_null)
        {
            out.insert(group.to_string(), field(row, group).clone());
        }
        if let Some(ref url) = self.table.record_url_fn {
            out.insert("_recordUrl".into(), url(row));
        }
        let meta = |pick: fn(&Column) -> Option<&crate::dsl::table::RowTextFn>| {
            self.table
                .meta_columns()
                .filter_map(|c| {
                    let text = pick(c)?(row).filter(|t| !t.is_empty())?;
                    Some((c.name.clone(), Value::String(text)))
                })
                .collect::<Map<String, Value>>()
        };
        for (key, map) in [
            ("_tooltips", meta(|c| c.tooltip_fn.as_ref())),
            ("_descriptions", meta(|c| c.description_fn.as_ref())),
        ] {
            if !map.is_empty() {
                out.insert(key.into(), Value::Object(map));
            }
        }
        out
    }

    /// translatable → `format_using` → the kind's format. Editable cells stop after the
    /// translatable step: the inline editor needs the stored value.
    pub(crate) fn value(&self, col: &Column, row: &Row) -> Value {
        let raw = field(row, &col.name);
        let value = match col.translatable {
            true => pick_translation(raw, self.locale),
            false => raw.clone(),
        };
        if col.is_editable() {
            return value;
        }
        match col.format_fn {
            Some(ref format) => format(&value, row),
            None => kind_format(col.kind.as_deref().unwrap_or(""), &col.kind_meta, &value),
        }
    }
}

/// `row[name]`, else the dotted path into nested objects (`author.name`), else `null`.
pub(crate) fn field<'r>(row: &'r Row, name: &str) -> &'r Value {
    if let Some(value) = row.get(name) {
        return value;
    }
    let mut parts = name.split('.');
    let first = parts.next().and_then(|p| row.get(p));
    parts
        .try_fold(first, |at, part| Some(at?.get(part)))
        .flatten()
        .unwrap_or(&Value::Null)
}

/// `TranslatableValue::pick`: the locale map's value in `locale`, else its first filled
/// one; a JSON-encoded map or scalar is decoded first; a plain value passes through.
fn pick_translation(raw: &Value, locale: &str) -> Value {
    let Some(map) = locale_map(raw) else {
        return decode_scalar(raw);
    };
    let filled = |v: &&Value| !v.is_null() && v.as_str() != Some("");
    map.get(locale)
        .filter(filled)
        .or_else(|| map.values().find(filled))
        .cloned()
        .unwrap_or(Value::Null)
}

fn locale_map(raw: &Value) -> Option<Map<String, Value>> {
    match raw {
        Value::Object(map) => Some(map.clone()),
        Value::String(text) if text.starts_with('{') => serde_json::from_str(text).ok(),
        _ => None,
    }
}

/// A JSON column of a row written before the field became translatable holds an encoded
/// scalar (`"text"`): decoded, so it does not show its quotes.
fn decode_scalar(raw: &Value) -> Value {
    match raw {
        Value::String(text) if text.starts_with('"') => {
            serde_json::from_str::<String>(text).map_or_else(|_| raw.clone(), Value::String)
        }
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::dsl::{BadgeSpec, S};

    fn row(value: Value) -> Row {
        value.as_object().cloned().expect("object row")
    }

    fn project(table: &TableBuilder, raw: Value) -> Value {
        let projection = Projection {
            table,
            key: "id",
            locale: "en",
        };
        Value::Object(projection.row(&row(raw)))
    }

    #[test]
    fn rows_carry_only_visible_columns_and_meta() {
        let table = S::new()
            .table("users")
            .columns([
                Column::new("name").tooltip_using(|r| r["email"].as_str().map(String::from)),
                Column::new("role").hidden(),
                Column::new("note").visible(false),
                Column::new("contact").group([Column::new("email"), Column::new("phone")]),
            ])
            .groups("team", false, false)
            .record_url(|r| json!(format!("/users/{}", r["id"])));
        let out = project(
            &table,
            json!({ "id": 7, "name": "Ann", "role": "admin", "note": "x", "email": "a@b.c",
                    "password": "hash", "team": "core" }),
        );
        assert_eq!(
            out,
            json!({ "id": 7, "_key": 7, "name": "Ann", "email": "a@b.c", "phone": null,
                    "team": "core", "_recordUrl": "/users/7", "_tooltips": { "name": "a@b.c" } })
        );
    }

    #[test]
    fn link_replaces_the_value_and_kinds_format() {
        let table = S::new().table("posts").columns([
            Column::new("created_at").date("d.m.Y"),
            Column::new("slug").link(
                |r| json!(format!("/p/{}", r["slug"].as_str().unwrap_or(""))),
                false,
                None,
            ),
            Column::new("price").money("EUR"),
            Column::new("views").decimals(0),
            Column::new("title")
                .format_using(|v, r| json!(format!("{} #{}", v.as_str().unwrap_or(""), r["id"]))),
            Column::new("stock").number_input().decimals(2),
            Column::new("status").badge([("new", BadgeSpec::new("New", "info"))]),
            Column::new("name").translatable(),
        ]);
        let out = project(
            &table,
            json!({ "id": 1, "created_at": "2026-11-30 10:00:00", "slug": "hello", "price": 1999,
                    "views": "12345", "title": "Hi", "stock": 3.5, "status": "new",
                    "name": "{\"uk\":\"Привіт\",\"en\":\"\"}" }),
        );
        assert_eq!(out["created_at"], json!("30.11.2026"));
        assert_eq!(out["slug"], json!("/p/hello"));
        assert_eq!(out["price"], json!("19.99 EUR"));
        assert_eq!(out["views"], json!("12,345"));
        assert_eq!(out["title"], json!("Hi #1"));
        assert_eq!(out["stock"], json!(3.5), "editable cells stay raw");
        assert_eq!(out["status"], json!("new"));
        assert_eq!(
            out["name"],
            json!("Привіт"),
            "empty default locale falls back"
        );
        assert!(out.get("_link_slug").is_none());
    }

    #[test]
    fn translations_pick_the_locale() {
        assert_eq!(
            pick_translation(&json!({ "en": "Hi", "uk": "Ой" }), "en"),
            json!("Hi")
        );
        assert_eq!(pick_translation(&json!("\"plain\""), "en"), json!("plain"));
        assert_eq!(pick_translation(&json!("plain"), "en"), json!("plain"));
        assert_eq!(pick_translation(&json!({ "en": "" }), "en"), Value::Null);
    }
}
