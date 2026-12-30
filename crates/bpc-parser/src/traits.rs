mod assoc;
mod bounds;
mod rewrite;
mod rewrite_expr;
mod validate;

use crate::ast::{Attribute, ImplItem, Item, ItemKind, TraitItem};
use bounds::{BoundCalls, validate_and_resolve};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use rewrite::rewrite_item;
use rewrite_expr::Dispatch;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use validate::{choose_name, error, validate_impls};

pub fn validate(items: &[Item], file: &str) -> Result<(), Vec<Diagnostic>> {
    let mut errors = Vec::new();
    let mut traits: BTreeMap<String, TraitItem> = BTreeMap::new();
    let mut impls: Vec<(ByteSpan, ImplItem)> = Vec::new();
    for item in items {
        match &item.kind {
            ItemKind::Trait(item_trait) => {
                traits.insert(item_trait.name.clone(), item_trait.clone());
            }
            ItemKind::Impl(item_impl) => impls.push((item.span, item_impl.clone())),
            _ => {}
        }
    }
    validate_impls(&impls, &traits, file, &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

struct Maps {
    mapping: BTreeMap<(String, String), String>,
    trait_mapping: BTreeMap<String, String>,
    impl_types: BTreeSet<(String, String)>,
    impl_names: BTreeMap<(String, String, String), String>,
}

pub fn desugar(items: Vec<Item>, file: &str) -> Result<Vec<Item>, Vec<Diagnostic>> {
    let items = assoc::expand(items);
    let mut errors = Vec::new();
    let mut traits = BTreeMap::new();
    let mut impls = Vec::new();
    collect_defs(&items, &mut traits, &mut impls, file, &mut errors);
    let mut used: BTreeSet<String> = items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Function(function) => Some(function.name.clone()),
            _ => None,
        })
        .collect();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (_, item_impl) in &impls {
        for method in &item_impl.methods {
            *counts.entry(method.name.clone()).or_default() += 1;
        }
    }
    let mut maps = Maps {
        mapping: BTreeMap::new(),
        trait_mapping: BTreeMap::new(),
        impl_types: BTreeSet::new(),
        impl_names: BTreeMap::new(),
    };
    let mut generated = Vec::new();
    for (_, item_impl) in &impls {
        register_impl(
            item_impl,
            &traits,
            &counts,
            &mut used,
            &mut maps,
            &mut generated,
        );
    }
    let dispatch = Dispatch::new(&maps.impl_names);
    let mut output = Vec::new();
    for mut item in items {
        if matches!(item.kind, ItemKind::Trait(_) | ItemKind::Impl(_)) {
            continue;
        }
        let calls = match &item.kind {
            ItemKind::Function(function) => validate_and_resolve(
                function,
                &traits,
                &maps.impl_types,
                &maps.impl_names,
                file,
                &mut errors,
            ),
            _ => BoundCalls::default(),
        };
        rewrite_item(
            &mut item,
            &maps.mapping,
            &maps.trait_mapping,
            &calls,
            &dispatch,
        );
        output.push(item);
    }
    for item in &mut generated {
        rewrite_item(
            item,
            &maps.mapping,
            &maps.trait_mapping,
            &BoundCalls::default(),
            &dispatch,
        );
        output.push(item.clone());
    }
    if errors.is_empty() {
        Ok(output)
    } else {
        Err(errors)
    }
}

fn collect_defs(
    items: &[Item],
    traits: &mut BTreeMap<String, TraitItem>,
    impls: &mut Vec<(ByteSpan, ImplItem)>,
    file: &str,
    errors: &mut Vec<Diagnostic>,
) {
    for item in items {
        match &item.kind {
            ItemKind::Trait(item_trait) => {
                if traits
                    .insert(item_trait.name.clone(), item_trait.clone())
                    .is_some()
                {
                    error(
                        errors,
                        file,
                        "E0440",
                        format!("trait `{}` is declared more than once", item_trait.name),
                        item.span,
                        "keep one trait declaration with this name",
                    );
                }
            }
            ItemKind::Impl(item_impl) => impls.push((item.span, item_impl.clone())),
            _ => {}
        }
    }
}

fn register_impl(
    item_impl: &ImplItem,
    traits: &BTreeMap<String, TraitItem>,
    counts: &BTreeMap<String, usize>,
    used: &mut BTreeSet<String>,
    maps: &mut Maps,
    generated: &mut Vec<Item>,
) {
    let constraints = traits
        .get(&item_impl.trait_name)
        .map_or_else(Vec::new, |item_trait| item_trait.constraints.clone());
    maps.impl_types
        .insert((item_impl.trait_name.clone(), item_impl.type_name.clone()));
    for method in &item_impl.methods {
        let actual = choose_name(item_impl, method, counts, used, generated);
        used.insert(actual.clone());
        maps.mapping.insert(
            (item_impl.type_name.clone(), method.name.clone()),
            actual.clone(),
        );
        if let Entry::Vacant(entry) = maps.trait_mapping.entry(method.name.clone()) {
            entry.insert(actual.clone());
        }
        maps.impl_names.insert(
            (
                item_impl.trait_name.clone(),
                item_impl.type_name.clone(),
                method.name.clone(),
            ),
            actual.clone(),
        );
        let mut function = method.clone();
        function.name = actual;
        function.bounds.extend(item_impl.bounds.clone());
        function.attributes.extend(constraints.clone());
        function.attributes.push(Attribute {
            name: "trait".to_owned(),
            arg: Some(item_impl.trait_name.clone()),
            span: function.body.span,
        });
        generated.push(Item {
            kind: ItemKind::Function(function),
            span: method.body.span,
        });
    }
}
