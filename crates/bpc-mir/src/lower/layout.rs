use bpc_hir::HirProgram;
use bpc_resolver::DefId;
use bpc_typecheck::Ty;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FieldLayout {
    pub offset_words: u32,
    pub ty: Ty,
    pub words: u32,
}

#[derive(Clone, Debug)]
pub struct Layouts {
    pub structs: HashMap<DefId, Vec<FieldLayout>>,
    pub enums: HashSet<DefId>,
}

impl Layouts {
    pub fn new(hir: &HirProgram) -> Self {
        let enums = hir.enums.iter().map(|item| item.def).collect();
        let mut layouts = Self {
            structs: HashMap::new(),
            enums,
        };
        let mut visiting = HashSet::new();
        for item in &hir.structs {
            let _ = compute_struct(hir, item.def, &mut layouts.structs, &mut visiting);
        }
        layouts
    }

    pub fn is_aggregate(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Array { .. } => true,
            Ty::Named(def) => self.structs.contains_key(def),
            _ => false,
        }
    }

    pub fn words_of(&self, ty: &Ty) -> u32 {
        match ty {
            Ty::Array { length, element } => {
                let Some(value) = length else {
                    return 2;
                };
                let count = u32::try_from(*value).ok();
                count
                    .unwrap_or(1)
                    .saturating_mul(self.words_of(element))
                    .max(1)
            }
            Ty::Named(def) => {
                if self.enums.contains(def) {
                    1
                } else {
                    self.structs.get(def).map_or(1, |fields| {
                        fields
                            .iter()
                            .fold(0_u32, |total, field| total.saturating_add(field.words))
                            .max(1)
                    })
                }
            }
            _ => 1,
        }
    }

    pub fn field(&self, def: DefId, index: u32) -> Option<&FieldLayout> {
        let index = usize::try_from(index).ok()?;
        self.structs.get(&def)?.get(index)
    }
}

fn compute_struct(
    hir: &HirProgram,
    def: DefId,
    cache: &mut HashMap<DefId, Vec<FieldLayout>>,
    visiting: &mut HashSet<DefId>,
) -> Vec<FieldLayout> {
    if let Some(layout) = cache.get(&def) {
        return layout.clone();
    }
    if !visiting.insert(def) {
        return Vec::new();
    }
    let Some(item) = hir.structs.iter().find(|item| item.def == def) else {
        visiting.remove(&def);
        return Vec::new();
    };
    let fields = item.fields.clone();
    let mut layout = Vec::with_capacity(fields.len());
    let mut offset = 0_u32;
    for field in fields {
        let ty = field.ty;
        let words = words_of_ty(hir, &ty, cache, visiting);
        layout.push(FieldLayout {
            offset_words: offset,
            ty,
            words,
        });
        offset = offset.saturating_add(words);
    }
    visiting.remove(&def);
    cache.insert(def, layout.clone());
    layout
}

fn words_of_ty(
    hir: &HirProgram,
    ty: &Ty,
    cache: &mut HashMap<DefId, Vec<FieldLayout>>,
    visiting: &mut HashSet<DefId>,
) -> u32 {
    match ty {
        Ty::Array { length, element } => {
            let Some(length) = length else {
                return 2;
            };
            let count = u32::try_from(*length).unwrap_or(1);
            count
                .saturating_mul(words_of_ty(hir, element, cache, visiting))
                .max(1)
        }
        Ty::Named(def) => {
            if hir.enums.iter().any(|item| item.def == *def) {
                1
            } else {
                let fields = compute_struct(hir, *def, cache, visiting);
                fields
                    .iter()
                    .fold(0_u32, |total, field| total.saturating_add(field.words))
                    .max(1)
            }
        }
        _ => 1,
    }
}
