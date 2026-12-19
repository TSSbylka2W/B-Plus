mod build;
mod clone;
mod debug;
mod eq;
mod generate;
mod types;

use crate::ast::{Item, ItemKind, TestItem, TypeExpr};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use build::Builder;
use generate::{helper_function, impl_item, trait_item};
use std::collections::{BTreeMap, BTreeSet};
use types::{Derive, TypeDef, collect, push_error};

pub struct Context<'a> {
    builder: Builder,
    types: BTreeMap<String, TypeDef>,
    helpers: BTreeMap<(String, Derive), String>,
    errors: Vec<Diagnostic>,
    file: &'a str,
    owner: String,
    owner_span: ByteSpan,
    temps: u32,
}

impl Context<'_> {
    fn error(&mut self, message: String, help: &str) {
        let file = self.file;
        let span = self.owner_span;
        push_error(&mut self.errors, file, span, message, help);
    }

    fn helper_for(&mut self, name: &str, derive: Derive) -> Option<String> {
        if let Some(helper) = self.helpers.get(&(name.to_owned(), derive)) {
            return Some(helper.clone());
        }
        let trait_name = derive.name();
        if self.types.contains_key(name) {
            self.error(
                format!(
                    "type `{name}` must also derive `{trait_name}` to be used in `{}`",
                    self.owner
                ),
                "add the missing trait to the #[derive(...)] attribute on that type",
            );
        } else {
            self.error(
                format!(
                    "cannot derive `{trait_name}` for `{}`: unsupported field type `{name}`",
                    self.owner
                ),
                "use a scalar, string, fixed array or a derived struct/enum",
            );
        }
        None
    }

    fn unsupported(&mut self, ty: &TypeExpr, derive: Derive) -> Option<()> {
        let trait_name = derive.name();
        let rendered = ty.render();
        self.error(
            format!(
                "cannot derive `{trait_name}` for `{}`: unsupported field type `{rendered}`",
                self.owner
            ),
            "use a scalar, string, fixed array or a derived struct/enum",
        );
        None
    }

    fn temp(&mut self, prefix: &str) -> String {
        self.temps = self.temps.saturating_add(1);
        format!("__bpc_{prefix}_{}", self.temps)
    }
}

pub fn expand(
    mut items: Vec<Item>,
    tests: &[TestItem],
    file: &str,
) -> Result<Vec<Item>, Vec<Diagnostic>> {
    let mut errors = Vec::new();
    let types = collect(&items, &mut errors, file);
    if !errors.is_empty() {
        return Err(errors);
    }
    if types.is_empty() {
        return Ok(items);
    }
    let existing: BTreeSet<String> = items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Function(function) => Some(function.name.clone()),
            _ => None,
        })
        .collect();
    let existing_traits: BTreeSet<String> = items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Trait(item_trait) => Some(item_trait.name.clone()),
            _ => None,
        })
        .collect();
    let mut used = existing;
    let mut helpers = BTreeMap::new();
    for (name, def) in &types {
        for derive in &def.derives {
            let clean: String = name
                .chars()
                .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
                .collect();
            let base = format!("__bpc_derive_{}_{clean}", derive.helper_word());
            let mut candidate = base.clone();
            let mut index = 1_u32;
            while !used.insert(candidate.clone()) {
                candidate = format!("{base}_{index}");
                index = index.saturating_add(1);
            }
            helpers.insert((name.clone(), *derive), candidate);
        }
    }
    let base_span = max_span(&items, tests).saturating_add(2);
    let mut context = Context {
        builder: Builder::new(base_span),
        types,
        helpers,
        errors: Vec::new(),
        file,
        owner: String::new(),
        owner_span: ByteSpan::saturating_new(0, 0),
        temps: 0,
    };
    let mut generated = Vec::new();
    let used_derives: BTreeSet<Derive> = context
        .types
        .values()
        .flat_map(|def| def.derives.iter().copied())
        .collect();
    for derive in &used_derives {
        if !existing_traits.contains(derive.name()) {
            generated.push(trait_item(&mut context, *derive));
        }
    }
    let defs: Vec<TypeDef> = context.types.values().cloned().collect();
    for def in &defs {
        for derive in &def.derives {
            context.owner.clone_from(&def.name);
            context.owner_span = def.span;
            let Some(helper) = helper_function(&mut context, def, *derive) else {
                continue;
            };
            generated.push(helper);
            if let Some(item_impl) = impl_item(&mut context, def, *derive) {
                generated.push(item_impl);
            }
        }
    }
    if context.errors.is_empty() {
        items.extend(generated);
        Ok(items)
    } else {
        Err(context.errors)
    }
}

fn max_span(items: &[Item], tests: &[TestItem]) -> u32 {
    let mut end = 0_u32;
    for item in items {
        end = end.max(item.span.end());
    }
    for test in tests {
        end = end.max(test.body.span.end());
    }
    end
}
