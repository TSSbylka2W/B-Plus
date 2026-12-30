use super::duplicate_branch::same_block;
use super::{Context, push};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{ImplItem, ItemKind};
use std::collections::BTreeMap;

struct ConcreteImpl<'a> {
    span: ByteSpan,
    item: &'a ImplItem,
}

fn split_wrapper(type_name: &str) -> Option<(String, String)> {
    let open = type_name.find('<')?;
    let inner = type_name.strip_suffix('>')?.get(open + 1..)?;
    Some((type_name.get(..open)?.to_owned(), inner.to_owned()))
}

fn same_methods(left: &ImplItem, right: &ImplItem) -> bool {
    if left.methods.len() != right.methods.len() {
        return false;
    }
    left.methods.iter().zip(&right.methods).all(|(a, b)| {
        a.name == b.name
            && a.params.len() == b.params.len()
            && a.params
                .iter()
                .zip(&b.params)
                .all(|(x, y)| x.name == y.name && x.ty == y.ty)
            && a.return_type == b.return_type
            && same_block(&a.body, &b.body)
    })
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    let mut generic: Vec<(&str, &str)> = Vec::new();
    let mut groups: BTreeMap<(String, String), Vec<ConcreteImpl<'_>>> = BTreeMap::new();
    for item in ctx.program.items() {
        let ItemKind::Impl(item_impl) = &item.kind else {
            continue;
        };
        let Some((wrapper, _)) = split_wrapper(&item_impl.type_name) else {
            continue;
        };
        if !item_impl.type_params.is_empty() {
            generic.push((
                item_impl.trait_name.as_str(),
                wrapper_owner(&item_impl.type_name),
            ));
            continue;
        }
        groups
            .entry((item_impl.trait_name.clone(), wrapper))
            .or_default()
            .push(ConcreteImpl {
                span: item.span,
                item: item_impl,
            });
    }
    for ((trait_name, wrapper), impls) in &groups {
        if impls.len() < 2 {
            continue;
        }
        let generic_exists = generic.iter().any(|(trait_name_ref, wrapper_ref)| {
            *trait_name_ref == trait_name && *wrapper_ref == wrapper
        });
        if generic_exists {
            continue;
        }
        let mut reported = vec![false; impls.len()];
        for index in 0..impls.len() {
            for other in (index + 1)..impls.len() {
                if same_methods(impls[index].item, impls[other].item) {
                    reported[index] = true;
                    reported[other] = true;
                }
            }
        }
        let duplicates = reported.iter().filter(|value| **value).count();
        if duplicates < 2 {
            continue;
        }
        for (index, entry) in impls.iter().enumerate() {
            if !reported[index] {
                continue;
            }
            let help = format!(
                "replace the duplicated concrete impls with one generic impl, for example `impl<T: Trait> {trait_name} for {wrapper}<T> {{ ... }}`"
            );
            push(
                ctx,
                out,
                "E0578",
                format!(
                    "`{trait_name}` has {duplicates} concrete impls for `{wrapper}<...>` with identical bodies; write one generic impl instead"
                ),
                entry.span,
                &help,
            );
        }
    }
}

fn wrapper_owner(type_name: &str) -> &str {
    type_name.split('<').next().unwrap_or(type_name)
}
