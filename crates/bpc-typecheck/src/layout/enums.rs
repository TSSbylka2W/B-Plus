use super::attrs::{align_up, base_layout};
use super::{EnumLayout, EnumVariantLayout, FieldLayout, StructLayout};
use crate::ty::{Ty, resolve_type};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{EnumItem, ItemKind, Program};
use bpc_resolver::{DefId, DefKind, Resolution};
use std::collections::{BTreeMap, BTreeSet};

pub fn compute(
    program: &Program,
    resolution: &Resolution,
    structs: &BTreeMap<DefId, StructLayout>,
) -> BTreeMap<DefId, EnumLayout> {
    let mut items = BTreeMap::new();
    for item in program.items() {
        if let ItemKind::Enum(item_enum) = &item.kind
            && let Some(def) = resolution.lookup_from_root(&item_enum.name)
            && resolution
                .def(def)
                .is_some_and(|def| def.kind() == DefKind::EnumType)
        {
            items.insert(def, (item_enum, item.span));
        }
    }
    let mut builder = EnumBuilder {
        resolution,
        structs,
        items,
        layouts: BTreeMap::new(),
        visiting: BTreeSet::new(),
    };
    let defs: Vec<DefId> = builder.items.keys().copied().collect();
    for def in defs {
        let _ = builder.compute(def);
    }
    builder.layouts
}

struct EnumBuilder<'a> {
    resolution: &'a Resolution,
    structs: &'a BTreeMap<DefId, StructLayout>,
    items: BTreeMap<DefId, (&'a EnumItem, ByteSpan)>,
    layouts: BTreeMap<DefId, EnumLayout>,
    visiting: BTreeSet<DefId>,
}

impl EnumBuilder<'_> {
    fn compute(&mut self, def: DefId) -> Option<(u64, u64)> {
        if let Some(layout) = self.layouts.get(&def) {
            return Some((layout.size, layout.align));
        }
        if !self.visiting.insert(def) {
            return Some((8, 8));
        }
        let Some((item, span)) = self.items.get(&def).copied() else {
            self.visiting.remove(&def);
            return Some((8, 8));
        };
        let has_payload = item
            .variants
            .iter()
            .any(|variant| !variant.fields.is_empty());
        let layout = if has_payload {
            self.payload_layout(def, item, span)?
        } else {
            Self::unit_layout(def, item)
        };
        self.visiting.remove(&def);
        let result = (layout.size, layout.align);
        self.layouts.insert(def, layout);
        Some(result)
    }

    fn unit_layout(def: DefId, item: &EnumItem) -> EnumLayout {
        let variants = item
            .variants
            .iter()
            .map(|_| EnumVariantLayout { fields: Vec::new() })
            .collect();
        EnumLayout {
            def,
            size: 8,
            align: 8,
            has_payload: false,
            variants,
        }
    }

    fn payload_layout(
        &mut self,
        def: DefId,
        item: &EnumItem,
        span: ByteSpan,
    ) -> Option<EnumLayout> {
        let mut max_align = 8_u64;
        for variant in &item.variants {
            for field in &variant.fields {
                let ty = resolve_type(field, self.resolution);
                let (_, align) = self.type_layout(&ty)?;
                max_align = max_align.max(align.max(1));
            }
        }
        let base = align_up(8, max_align)?;
        let mut variants = Vec::with_capacity(item.variants.len());
        let mut max_end = base;
        for variant in &item.variants {
            let mut fields = Vec::with_capacity(variant.fields.len());
            let mut cursor = base;
            for (index, field) in variant.fields.iter().enumerate() {
                let ty = resolve_type(field, self.resolution);
                let (size, align) = self.type_layout(&ty)?;
                let natural = align.max(1);
                let offset = align_up(cursor, natural)?;
                let end = offset.checked_add(size)?;
                let layout = FieldLayout {
                    name: index.to_string(),
                    ty,
                    offset,
                    size,
                    align: natural,
                    natural_align: natural,
                    unaligned: false,
                    span,
                };
                fields.push(layout);
                cursor = end;
                max_end = max_end.max(cursor);
            }
            variants.push(EnumVariantLayout { fields });
        }
        let size = align_up(max_end, max_align)?.max(8);
        Some(EnumLayout {
            def,
            size,
            align: max_align,
            has_payload: true,
            variants,
        })
    }

    fn type_layout(&mut self, ty: &Ty) -> Option<(u64, u64)> {
        match ty {
            Ty::Named(def) => {
                if let Some(layout) = self.structs.get(def) {
                    return Some((layout.size, layout.align));
                }
                if let Some(layout) = self.layouts.get(def) {
                    return Some((layout.size, layout.align));
                }
                if self.items.contains_key(def) {
                    return self.compute(*def);
                }
                Some((8, 8))
            }
            Ty::Array {
                length: Some(count),
                element,
            } => {
                let (size, align) = self.type_layout(element)?;
                Some((size.checked_mul(*count)?, align))
            }
            Ty::Array { length: None, .. } => Some((16, 8)),
            _ => Some(base_layout(ty)),
        }
    }
}
