//! `#/$defs/node`: the generic envelope plus one typed options struct per `kind` refinement.

use serde_json::{Map, Value};

use super::builder::Builder;
use super::ir::{Arm, Def, Field, Matcher, NODE, Result, Ty};
use super::names::{pascal, snake};
use super::schema::{check_keywords, kind_matchers, string_list};

impl Builder<'_> {
    /// `#/$defs/node`: the envelope, plus one typed options struct per `kind` refinement.
    pub(super) fn node(&mut self, s: &Value, ptr: &str) -> Result<()> {
        let obj = check_keywords(s, ptr)?;
        let props = obj
            .get("properties")
            .and_then(Value::as_object)
            .ok_or("node has no properties")?;
        let required = string_list(obj.get("required"), ptr)?;
        if props.get("options").and_then(|o| o.get("$ref"))
            != Some(&Value::from("#/$defs/containerOptions"))
        {
            return Err(format!("{ptr}: node options must $ref containerOptions"));
        }
        let mut fields = Vec::new();
        for (key, schema) in props {
            let ty = if key == "options" {
                Ty::Param
            } else {
                self.shape(
                    schema,
                    &format!("Node{}", pascal(key)),
                    &format!("{ptr}/properties/{key}"),
                )?
            };
            fields.push(Field {
                json: key.clone(),
                ty,
                required: required.contains(key),
            });
        }
        let envelope = "NodeOf".to_owned();
        self.claim(&envelope)?;
        self.claim(NODE)?;
        let envelope_fields = fields.iter().map(|f| snake(&f.json)).collect();
        self.out.push(Def::Struct {
            name: envelope.clone(),
            doc: ptr.to_owned(),
            fields,
            closed: matches!(obj.get("additionalProperties"), Some(Value::Bool(false))),
            base: None,
            generic: true,
        });
        let base = self.defs_json["containerOptions"]["properties"]
            .as_object()
            .ok_or("containerOptions has no properties")?
            .clone();
        let mut arms = Vec::new();
        for (i, branch) in obj
            .get("allOf")
            .and_then(Value::as_array)
            .ok_or("node has no allOf")?
            .iter()
            .enumerate()
        {
            arms.extend(self.kind_branch(branch, &base, &format!("{ptr}/allOf/{i}"))?);
        }
        self.out.push(Def::NodeEnum {
            envelope,
            envelope_fields,
            arms,
            fallback: "ContainerOptions".to_owned(),
        });
        Ok(())
    }

    fn kind_branch(
        &mut self,
        branch: &Value,
        base: &Map<String, Value>,
        ptr: &str,
    ) -> Result<Vec<Arm>> {
        let kind = &branch["if"]["properties"]["kind"];
        let then = branch["then"]
            .as_object()
            .ok_or_else(|| format!("{ptr}: kind refinement without then"))?;
        // `then.required` (e.g. liveRegion needs `name`) only asserts: the envelope is shared.
        if then.keys().any(|k| k != "properties" && k != "required")
            || then["properties"]
                .as_object()
                .is_none_or(|p| p.keys().any(|k| k != "options"))
        {
            return Err(format!("{ptr}: a kind refinement may only refine options"));
        }
        let matchers = kind_matchers(kind, ptr)?;
        let first = match &matchers[0] {
            Matcher::Exact(k) | Matcher::Prefix(k) => pascal(k),
        };
        let options = format!("{first}Options");
        let opts_ptr = format!("{ptr}/then/properties/options");
        let opts = check_keywords(&then["properties"]["options"], &opts_ptr)?;
        if opts.get("type").is_some_and(|t| t != "object") {
            return Err(format!("{opts_ptr}: options refinement is not an object"));
        }
        self.structure(opts, &options, &opts_ptr, Some(base))?;
        let mut arms = Vec::new();
        for matcher in matchers {
            let variant = match &matcher {
                Matcher::Exact(k) | Matcher::Prefix(k) => pascal(k),
            };
            if variant != first {
                self.claim(&format!("{variant}Options"))?;
                self.out.push(Def::Alias {
                    name: format!("{variant}Options"),
                    doc: opts_ptr.clone(),
                    ty: Ty::Named(options.clone()),
                });
            }
            arms.push(Arm {
                options: format!("{variant}Options"),
                variant,
                matcher,
            });
        }
        Ok(arms)
    }
}
