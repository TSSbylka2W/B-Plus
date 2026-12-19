use super::validate::error;
use crate::ast::{FunctionItem, TraitItem};
use bpc_diagnostics::Diagnostic;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct BoundCalls {
    by_trait: BTreeMap<(String, String), Option<String>>,
    by_method: BTreeMap<String, Option<String>>,
}

impl BoundCalls {
    pub(super) fn resolve(&self, owner: &str, name: &str) -> Option<&str> {
        if let Some(Some(actual)) = self.by_trait.get(&(owner.to_owned(), name.to_owned())) {
            return Some(actual.as_str());
        }
        match self.by_method.get(name) {
            Some(Some(actual)) => Some(actual.as_str()),
            _ => None,
        }
    }
}

pub(super) fn validate_and_resolve(
    function: &FunctionItem,
    traits: &BTreeMap<String, TraitItem>,
    impl_types: &BTreeSet<(String, String)>,
    impl_names: &BTreeMap<(String, String, String), String>,
    file: &str,
    errors: &mut Vec<Diagnostic>,
) -> BoundCalls {
    let mut calls = BoundCalls::default();
    let mut seen = BTreeSet::new();
    for bound in &function.bounds {
        if !seen.insert((bound.ty.clone(), bound.trait_name.clone())) {
            continue;
        }
        let Some(item_trait) = traits.get(&bound.trait_name) else {
            error(
                errors,
                file,
                "E0443",
                format!(
                    "trait bound on `{}` refers to unknown trait `{}`",
                    bound.ty, bound.trait_name
                ),
                bound.span,
                "declare the trait before using it as a bound",
            );
            continue;
        };
        let implemented = impl_types.contains(&(bound.trait_name.clone(), bound.ty.clone()));
        if !implemented {
            error(
                errors,
                file,
                "E0443",
                format!(
                    "type `{}` does not implement trait `{}` required by `{}`",
                    bound.ty, bound.trait_name, function.name
                ),
                bound.span,
                "implement the trait for this type or instantiate the generic function with another type",
            );
            continue;
        }
        for method in &item_trait.methods {
            let key = (
                bound.trait_name.clone(),
                bound.ty.clone(),
                method.name.clone(),
            );
            let Some(actual) = impl_names.get(&key) else {
                continue;
            };
            merge(
                &mut calls.by_trait,
                (bound.trait_name.clone(), method.name.clone()),
                actual.clone(),
            );
            merge(&mut calls.by_method, method.name.clone(), actual.clone());
        }
    }
    calls
}

fn merge<K: Ord>(map: &mut BTreeMap<K, Option<String>>, key: K, actual: String) {
    match map.entry(key) {
        Entry::Vacant(entry) => {
            entry.insert(Some(actual));
        }
        Entry::Occupied(mut entry) => {
            if entry.get().as_deref() != Some(actual.as_str()) {
                entry.insert(None);
            }
        }
    }
}
