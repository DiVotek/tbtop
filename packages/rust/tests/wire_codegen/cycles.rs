//! Boxing the struct fields that would make a type contain itself by value.

use std::collections::{BTreeMap, BTreeSet};

use super::ir::{Def, Ty};

/// Box struct fields that would otherwise make a type contain itself by value.
pub(super) fn box_by_value_cycles(defs: &mut [Def]) {
    let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for def in defs.iter() {
        let targets = edges.entry(def.name().to_owned()).or_default();
        match def {
            Def::Struct { fields, .. } => fields.iter().for_each(|f| by_value(&f.ty, targets)),
            Def::Tagged { variants, .. } | Def::Untagged { variants, .. } => {
                variants.iter().for_each(|v| by_value(&v.ty, targets));
            }
            Def::Alias { ty, .. } => by_value(ty, targets),
            Def::Enum { .. } | Def::NodeEnum { .. } => {}
        }
    }
    for def in defs.iter_mut() {
        let Def::Struct { name, fields, .. } = def else {
            continue;
        };
        for field in fields.iter_mut() {
            let mut direct = BTreeSet::new();
            by_value(&field.ty, &mut direct);
            if direct.iter().any(|t| reaches(&edges, t, name)) {
                field.ty = boxed(std::mem::replace(&mut field.ty, Ty::Any));
            }
        }
    }
}

pub(super) fn by_value(ty: &Ty, out: &mut BTreeSet<String>) {
    match ty {
        Ty::Named(n) => {
            out.insert(n.clone());
        }
        Ty::Nullable(inner) => by_value(inner, out),
        _ => {}
    }
}

pub(super) fn boxed(ty: Ty) -> Ty {
    match ty {
        Ty::Nullable(inner) => Ty::Nullable(Box::new(boxed(*inner))),
        other => Ty::Boxed(Box::new(other)),
    }
}

pub(super) fn reaches(edges: &BTreeMap<String, BTreeSet<String>>, from: &str, to: &str) -> bool {
    let mut stack = vec![from.to_owned()];
    let mut seen = BTreeSet::new();
    while let Some(n) = stack.pop() {
        if n == to {
            return true;
        }
        if seen.insert(n.clone()) {
            stack.extend(edges.get(&n).into_iter().flatten().cloned());
        }
    }
    false
}
