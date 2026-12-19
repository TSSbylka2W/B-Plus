use crate::ast::{FunctionItem, ImplItem, Item, ItemKind, TraitItem};

use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn choose_name(
    item_impl: &ImplItem,
    method: &FunctionItem,
    counts: &BTreeMap<String, usize>,
    used: &BTreeSet<String>,
    generated: &[Item],
) -> String {
    let unique_plain =
        counts.get(&method.name).copied().unwrap_or(0) == 1 && !used.contains(&method.name);
    if unique_plain {
        return method.name.clone();
    }
    let clean_type: String = item_impl
        .type_name
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect();
    let clean_trait: String = item_impl
        .trait_name
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect();
    let base = format!("{clean_type}__{clean_trait}__{}", method.name);
    if !used.contains(&base)
        && !generated
            .iter()
            .any(|item| matches!(&item.kind, ItemKind::Function(function) if function.name == base))
    {
        return base;
    }
    let mut index = 1_usize;
    loop {
        let candidate = format!("{base}_{index}");
        if !used.contains(&candidate)
            && !generated.iter().any(|item| matches!(&item.kind, ItemKind::Function(function) if function.name == candidate))
        {
            return candidate;
        }
        index = index.saturating_add(1);
    }
}

pub(super) fn validate_impls(
    impls: &[(ByteSpan, ImplItem)],
    traits: &BTreeMap<String, TraitItem>,
    file: &str,
    errors: &mut Vec<Diagnostic>,
) {
    for (span, item_impl) in impls {
        let Some(item_trait) = traits.get(&item_impl.trait_name) else {
            error(
                errors,
                file,
                "E0440",
                format!("impl references unknown trait `{}`", item_impl.trait_name),
                *span,
                "declare the trait before implementing it",
            );
            continue;
        };
        let bindings = super::assoc::bindings(item_impl);
        for required in &item_trait.types {
            if !bindings.contains_key(&required.name) {
                error(
                    errors,
                    file,
                    "E0440",
                    format!(
                        "impl of `{}` for `{}` is missing associated type `{}`",
                        item_impl.trait_name, item_impl.type_name, required.name
                    ),
                    *span,
                    "add `type Name = ConcreteType;` to the impl",
                );
            }
        }
        for binding in &item_impl.types {
            if !item_trait
                .types
                .iter()
                .any(|decl| decl.name == binding.name)
            {
                error(
                    errors,
                    file,
                    "E0440",
                    format!(
                        "impl of `{}` for `{}` defines unknown associated type `{}`",
                        item_impl.trait_name, item_impl.type_name, binding.name
                    ),
                    binding.span,
                    "declare the associated type in the trait or remove the binding",
                );
            }
        }
        for required in &item_trait.methods {
            let Some(method) = item_impl
                .methods
                .iter()
                .find(|method| method.name == required.name)
            else {
                error(
                    errors,
                    file,
                    "E0440",
                    format!(
                        "impl of `{}` for `{}` is missing method `{}`",
                        item_impl.trait_name, item_impl.type_name, required.name
                    ),
                    *span,
                    "implement every method declared by the trait",
                );
                continue;
            };
            let params_match = method.params.len() == required.params.len()
                && method
                    .params
                    .iter()
                    .zip(&required.params)
                    .all(|(left, right)| {
                        left.ty.render()
                            == super::assoc::resolve_ty(&right.ty, &item_impl.type_name, &bindings)
                                .render()
                    });
            let return_matches = method.return_type.render()
                == super::assoc::resolve_ty(&required.return_type, &item_impl.type_name, &bindings)
                    .render();
            if !params_match || !return_matches {
                error(
                    errors,
                    file,
                    "E0440",
                    format!(
                        "method `{}` does not match the signature declared by trait `{}`",
                        required.name, item_impl.trait_name
                    ),
                    method.body.span,
                    "use the exact parameter and return types from the trait declaration",
                );
            }
        }
    }
}

pub(super) fn error(
    errors: &mut Vec<Diagnostic>,
    file: &str,
    code: &str,
    message: String,
    span: ByteSpan,
    help: &str,
) {
    if let Ok(diagnostic) = Diagnostic::try_new(code, Severity::Error, Stage::Frontend, message) {
        errors.push(
            diagnostic
                .with_file(file.to_owned())
                .with_span(span)
                .with_help(help),
        );
    }
}
