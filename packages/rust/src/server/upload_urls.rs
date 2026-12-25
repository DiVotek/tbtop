//! Stored upload paths as `{path, url}` in the records a page ships (PHP
//! `UploadFieldUrl::applyToRecord`): the form's own uploads and those in repeater rows,
//! on a page form and in a modal's query data. A bare path would show its file's name
//! beside an empty thumbnail.

use serde_json::{Map, Value, json};

use crate::dsl::node::Node;
use crate::dsl::walk::{Interactive, walk};
use crate::dsl::{FieldBuilder, FormBuilder};
use crate::error::AdminError;

use super::context::ResolvedPage;
use super::panel::Disk;
use super::uploads::{config_of, file_url};

/// `record` with each stored upload of `form` as `{path, url}`; unchanged without a disk.
pub(crate) fn with_upload_urls(
    page: &ResolvedPage,
    form: &FormBuilder,
    record: Map<String, Value>,
) -> Result<Map<String, Value>, AdminError> {
    let Some(disk) = page.admin().disk.as_deref() else {
        return Ok(record);
    };
    let scope = Scope { page, disk };
    scope.record(record, &form.top_level_fields(), true)
}

struct Scope<'a> {
    page: &'a ResolvedPage,
    disk: &'a dyn Disk,
}

impl Scope<'_> {
    /// One scope: the form (an absent upload ships as null) or one repeater row.
    fn record(
        &self,
        mut record: Map<String, Value>,
        fields: &[&FieldBuilder],
        top: bool,
    ) -> Result<Map<String, Value>, AdminError> {
        for field in fields {
            let name = field.name();
            let present = record.contains_key(name);
            if field.kind() == "upload" {
                if present || top {
                    let value = record.remove(name).unwrap_or(Value::Null);
                    record.insert(name.to_string(), self.upload(field, value)?);
                }
                continue;
            }
            if field.nested_fields.is_empty() || !present {
                continue;
            }
            let rows: Vec<&FieldBuilder> = field.nested_fields.iter().collect();
            let value = record.remove(name).unwrap_or(Value::Null);
            let value = match value {
                Value::Array(list) => Value::Array(
                    list.into_iter()
                        .map(|row| match row {
                            Value::Object(row) => self.record(row, &rows, false).map(Value::Object),
                            other => Ok(other),
                        })
                        .collect::<Result<_, _>>()?,
                ),
                Value::Object(row) => Value::Object(self.record(row, &rows, false)?),
                other => other,
            };
            record.insert(name.to_string(), value);
        }
        Ok(record)
    }

    fn upload(&self, field: &FieldBuilder, value: Value) -> Result<Value, AdminError> {
        match value {
            Value::Object(locales)
                if field.is_translatable_leaf() && path_of(&locales).is_none() =>
            {
                let mut out = Map::new();
                for (locale, value) in locales {
                    out.insert(locale, self.files(field, value)?);
                }
                Ok(Value::Object(out))
            }
            other => self.files(field, other),
        }
    }

    /// One stored file, or a list of them for a multiple field; anything else as it is.
    fn files(&self, field: &FieldBuilder, value: Value) -> Result<Value, AdminError> {
        match value {
            Value::Array(list) if field.is_multiple() => list
                .into_iter()
                .filter(|item| file_path(item).is_some())
                .map(|item| self.files(field, item))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array),
            other => match file_path(&other) {
                Some(path) => {
                    let config = config_of(field);
                    let url = file_url(self.page, self.disk, field.name(), &config, &path)?;
                    Ok(json!({ "path": path, "url": url }))
                }
                None => Ok(other),
            },
        }
    }
}

/// A bare stored path or a `{path, url}` envelope's path.
fn file_path(value: &Value) -> Option<String> {
    match value {
        Value::String(path) => Some(path.clone()),
        Value::Object(map) => path_of(map),
        _ => None,
    }
}

fn path_of(map: &Map<String, Value>) -> Option<String> {
    map.get("path").and_then(Value::as_str).map(String::from)
}

/// The form in the modal body of the action named `action`, if the page has one.
pub(crate) fn modal_form<'a>(structure: &'a Node, action: &str) -> Option<&'a FormBuilder> {
    let mut found = None;
    walk(structure, &mut |node| {
        if found.is_some() {
            return;
        }
        if let Some(Interactive::Action(builder)) = &node.interactive
            && builder.name == action
        {
            found = node.children.iter().find_map(first_form);
        }
    });
    found
}

fn first_form(node: &Node) -> Option<&FormBuilder> {
    if let Some(Interactive::Form(form)) = &node.interactive {
        return Some(form);
    }
    node.children.iter().find_map(first_form)
}
