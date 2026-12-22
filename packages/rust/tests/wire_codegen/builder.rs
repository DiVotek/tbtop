//! Schema → type model: walks `$defs`, naming every inline type by its path.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use super::cycles::box_by_value_cycles;
use super::ir::{Def, Field, Result, Ty, Variant};
use super::names::pascal;
use super::schema::{
    check_keywords, discriminator, ref_type, string_list, types_of, union_branches, variant_name,
};

/// Type names the generic naming would make awkward, by JSON pointer.
const TYPE_NAMES: &[(&str, &str)] = &[
    ("#/$defs/effects/items", "Effect"),
    ("#/$defs/columns/items", "Column"),
];

/// Union variant names the schema gives no handle for, by JSON pointer.
pub(super) const VARIANT_NAMES: &[(&str, &str)] = &[
    (
        "#/$defs/containerOptions/properties/tabs/items/oneOf/0",
        "Panel",
    ),
    ("#/$defs/columnsSpec/oneOf/0", "Uniform"),
    ("#/$defs/columnsSpec/oneOf/1", "Breakpoints"),
    ("#/$defs/condition/oneOf/0", "Compare"),
    ("#/$defs/condition/oneOf/1", "Group"),
    ("#/$defs/condition/oneOf/2", "Not"),
    ("#/$defs/condition/oneOf/3", "Server"),
];

/// Keywords that only assert (bounds, patterns, cross-field rules): the runtime
/// JSON-Schema check keeps enforcing them, the types do not encode them.
pub(super) const ASSERTIONS: &[&str] = &[
    "minimum",
    "maximum",
    "minLength",
    "minItems",
    "pattern",
    "deprecated",
    "not",
    "if",
    "then",
    "else",
];

pub(super) const STRUCTURAL: &[&str] = &[
    "type",
    "properties",
    "required",
    "additionalProperties",
    "items",
    "$ref",
    "enum",
    "const",
    "oneOf",
    "anyOf",
    "allOf",
];

pub struct Builder<'a> {
    pub(super) defs_json: &'a Map<String, Value>,
    pub(super) out: Vec<Def>,
    names: BTreeSet<String>,
}

impl<'a> Builder<'a> {
    pub fn new(root: &'a Value) -> Result<Self> {
        let defs_json = root
            .get("$defs")
            .and_then(Value::as_object)
            .ok_or("schema has no $defs")?;
        Ok(Self {
            defs_json,
            out: Vec::new(),
            names: BTreeSet::new(),
        })
    }

    pub fn build(mut self) -> Result<Vec<Def>> {
        for (key, schema) in self.defs_json {
            let ptr = format!("#/$defs/{key}");
            if key == "node" {
                self.node(schema, &ptr)?;
                continue;
            }
            let name = pascal(key);
            let ty = self.shape(schema, &name, &ptr)?;
            // A nullable def names its non-null type; refs to it read `Option<…>`.
            let named = match &ty {
                Ty::Named(n) => *n == name,
                Ty::Nullable(inner) => matches!(&**inner, Ty::Named(n) if *n == name),
                _ => false,
            };
            if !named {
                self.claim(&name)?;
                self.out.push(Def::Alias { name, doc: ptr, ty });
            }
        }
        box_by_value_cycles(&mut self.out);
        Ok(self.out)
    }

    pub(super) fn claim(&mut self, name: &str) -> Result<()> {
        if self.names.insert(name.to_owned()) {
            return Ok(());
        }
        Err(format!("generated type name `{name}` is used twice"))
    }

    fn named(name: &str, ptr: &str) -> String {
        TYPE_NAMES
            .iter()
            .find(|(p, _)| *p == ptr)
            .map_or_else(|| name.to_owned(), |(_, n)| (*n).to_owned())
    }

    /// The type of `s`, emitting any definitions it needs under `name`.
    pub(super) fn shape(&mut self, s: &Value, name: &str, ptr: &str) -> Result<Ty> {
        let name = Self::named(name, ptr);
        let obj = check_keywords(s, ptr)?;
        if let Some(r) = obj.get("$ref") {
            return ref_type(r, self.defs_json, ptr);
        }
        if let Some((kw, branches)) = union_branches(obj, ptr)? {
            return self.union(branches, &name, &format!("{ptr}/{kw}"));
        }
        if let Some(values) = obj.get("enum") {
            return self.string_enum(values, &name, ptr);
        }
        if let Some(c) = obj.get("const") {
            return match c {
                Value::Bool(_) => Ok(Ty::Bool),
                Value::String(_) => self.string_enum(&Value::Array(vec![c.clone()]), &name, ptr),
                _ => Err(format!("{ptr}: unsupported const {c}")),
            };
        }
        let (types, nullable) = types_of(obj, ptr)?;
        let ty = match types.as_slice() {
            [] if obj.contains_key("properties") => self.object(obj, &name, ptr)?,
            [] => Ty::Any,
            [one] => self.single(one, obj, &name, ptr)?,
            many => self.scalar_union(many, &name, ptr)?,
        };
        Ok(if nullable {
            Ty::Nullable(Box::new(ty))
        } else {
            ty
        })
    }

    fn single(&mut self, ty: &str, obj: &Map<String, Value>, name: &str, ptr: &str) -> Result<Ty> {
        Ok(match ty {
            "string" => Ty::Str,
            "integer" => Ty::Int,
            "number" => Ty::Num,
            "boolean" => Ty::Bool,
            "array" => match obj.get("items") {
                Some(items) => Ty::Vec(Box::new(self.shape(
                    items,
                    &format!("{name}Item"),
                    &format!("{ptr}/items"),
                )?)),
                None => Ty::Vec(Box::new(Ty::Any)),
            },
            "object" => self.object(obj, name, ptr)?,
            other => return Err(format!("{ptr}: unsupported type `{other}`")),
        })
    }

    fn scalar_union(&mut self, types: &[String], name: &str, ptr: &str) -> Result<Ty> {
        let mut variants = Vec::new();
        for t in types {
            let ty = self.single(t, &Map::new(), name, ptr)?;
            if matches!(ty, Ty::Vec(_) | Ty::Object) {
                return Err(format!("{ptr}: type union with `{t}` is not supported"));
            }
            variants.push(Variant {
                name: pascal(t),
                rename: None,
                ty,
            });
        }
        self.claim(name)?;
        self.out.push(Def::Untagged {
            name: name.to_owned(),
            doc: ptr.to_owned(),
            variants,
        });
        Ok(Ty::Named(name.to_owned()))
    }

    fn string_enum(&mut self, values: &Value, name: &str, ptr: &str) -> Result<Ty> {
        let values = values
            .as_array()
            .ok_or_else(|| format!("{ptr}: enum is not an array"))?
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("{ptr}: non-string enum value {v}"))
            })
            .collect::<Result<Vec<_>>>()?;
        self.claim(name)?;
        self.out.push(Def::Enum {
            name: name.to_owned(),
            doc: ptr.to_owned(),
            values,
        });
        Ok(Ty::Named(name.to_owned()))
    }

    fn object(&mut self, obj: &Map<String, Value>, name: &str, ptr: &str) -> Result<Ty> {
        let addl = obj.get("additionalProperties");
        let Some(props) = obj.get("properties") else {
            return match addl {
                Some(Value::Object(schema)) => Ok(Ty::Map(Box::new(self.shape(
                    &Value::Object(schema.clone()),
                    &format!("{name}Value"),
                    &format!("{ptr}/additionalProperties"),
                )?))),
                Some(Value::Bool(false)) => self.structure(obj, name, ptr, None),
                _ => Ok(Ty::Object),
            };
        };
        if !props.is_object() {
            return Err(format!("{ptr}: properties is not an object"));
        }
        if matches!(addl, Some(Value::Object(_))) {
            return Err(format!(
                "{ptr}: properties with a typed additionalProperties"
            ));
        }
        self.structure(obj, name, ptr, None)
    }

    /// A struct from `properties`/`required`; `base` flattens the container options in.
    pub(super) fn structure(
        &mut self,
        obj: &Map<String, Value>,
        name: &str,
        ptr: &str,
        base: Option<&Map<String, Value>>,
    ) -> Result<Ty> {
        self.claim(name)?;
        let closed = matches!(obj.get("additionalProperties"), Some(Value::Bool(false)));
        let required = string_list(obj.get("required"), ptr)?;
        let empty = Map::new();
        let props = obj
            .get("properties")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let mut fields = Vec::new();
        for (key, schema) in props {
            let ty = self.shape(
                schema,
                &format!("{name}{}", pascal(key)),
                &format!("{ptr}/properties/{key}"),
            )?;
            fields.push(Field {
                json: key.clone(),
                ty,
                required: required.contains(key),
            });
        }
        // Required keys the refinement does not type itself take the base type.
        for key in required.iter().filter(|k| !props.contains_key(*k)) {
            let ty = match base.and_then(|b| b.get(key)) {
                Some(schema) => self.shape(
                    schema,
                    &format!("{name}{}", pascal(key)),
                    &format!("#/$defs/containerOptions/properties/{key}"),
                )?,
                None => Ty::Any,
            };
            fields.push(Field {
                json: key.clone(),
                ty,
                required: true,
            });
        }
        let base = (!closed && base.is_some()).then(|| "ContainerOptions".to_owned());
        self.out.push(Def::Struct {
            name: name.to_owned(),
            doc: ptr.to_owned(),
            fields,
            closed,
            base,
            generic: false,
        });
        Ok(Ty::Named(name.to_owned()))
    }

    /// A `oneOf`/`anyOf` at `ptr` (the pointer ends in the keyword).
    fn union(&mut self, branches: &[Value], name: &str, ptr: &str) -> Result<Ty> {
        let non_null: Vec<(usize, &Value)> = branches
            .iter()
            .enumerate()
            .filter(|(_, b)| b.get("type") != Some(&Value::from("null")))
            .collect();
        if non_null.len() < branches.len() {
            let [(i, only)] = non_null.as_slice() else {
                return Err(format!("{ptr}: null in a union of several types"));
            };
            let inner = self.shape(only, name, &format!("{ptr}/{i}"))?;
            return Ok(Ty::Nullable(Box::new(inner)));
        }
        if let Some(tag) = discriminator(branches) {
            return self.tagged(branches, &tag, name, ptr);
        }
        let mut variants = Vec::new();
        for (i, branch) in branches.iter().enumerate() {
            let bptr = format!("{ptr}/{i}");
            let vname = variant_name(branch, &bptr, i);
            let ty = self.shape(branch, &format!("{name}{vname}"), &bptr)?;
            variants.push(Variant {
                name: vname,
                rename: None,
                ty,
            });
        }
        self.claim(name)?;
        self.out.push(Def::Untagged {
            name: name.to_owned(),
            doc: ptr.to_owned(),
            variants,
        });
        Ok(Ty::Named(name.to_owned()))
    }

    fn tagged(&mut self, branches: &[Value], tag: &str, name: &str, ptr: &str) -> Result<Ty> {
        let mut variants = Vec::new();
        for (i, branch) in branches.iter().enumerate() {
            let mut obj = branch.as_object().cloned().unwrap_or_default();
            let value = obj["properties"][tag]["const"]
                .as_str()
                .ok_or_else(|| format!("{ptr}/{i}: tag is not a string const"))?
                .to_owned();
            // The enum carries the tag; the payload struct holds the rest.
            if let Some(Value::Object(props)) = obj.get_mut("properties") {
                props.remove(tag);
            }
            if let Some(Value::Array(req)) = obj.get_mut("required") {
                req.retain(|r| r != tag);
            }
            let vname = pascal(&value);
            let sname = format!("{name}{vname}");
            let bptr = format!("{ptr}/{i}");
            let ty = self.structure(&obj, &sname, &bptr, None)?;
            variants.push(Variant {
                name: vname,
                rename: Some(value),
                ty,
            });
        }
        self.claim(name)?;
        self.out.push(Def::Tagged {
            name: name.to_owned(),
            doc: ptr.to_owned(),
            tag: tag.to_owned(),
            variants,
        });
        Ok(Ty::Named(name.to_owned()))
    }
}
