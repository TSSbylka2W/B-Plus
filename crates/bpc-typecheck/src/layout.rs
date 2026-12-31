mod attrs;
mod builder;
mod enums;
pub mod gpu;
mod hot;
mod reorder;

use crate::ty::Ty;
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::Program;
use bpc_resolver::{DefId, DefKind, Resolution};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FieldLayout {
    pub name: String,
    pub ty: Ty,
    pub offset: u64,
    pub size: u64,
    pub align: u64,
    pub natural_align: u64,
    pub unaligned: bool,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StructLayout {
    pub def: DefId,
    pub size: u64,
    pub align: u64,
    pub packed: bool,
    pub repr_c: bool,
    pub gpu_layout: bool,
    pub fields: Vec<FieldLayout>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnumLayout {
    pub def: DefId,
    pub size: u64,
    pub align: u64,
    pub has_payload: bool,
    pub variants: Vec<EnumVariantLayout>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnumVariantLayout {
    pub fields: Vec<FieldLayout>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LayoutEngine {
    structs: BTreeMap<DefId, StructLayout>,
    enums: BTreeMap<DefId, EnumLayout>,
    enum_defs: BTreeSet<DefId>,
}

impl LayoutEngine {
    pub fn build(
        program: &Program,
        resolution: &Resolution,
        file: &str,
    ) -> (Self, Vec<Diagnostic>) {
        let enums = resolution
            .defs()
            .iter()
            .filter(|def| def.kind() == DefKind::EnumType)
            .map(|def| def.id())
            .collect();
        let mut builder = builder::Builder::new(program, resolution, file);
        for def in builder.defs() {
            let _ = builder.compute(def);
        }
        let (structs, mut errors) = builder.finish();
        let enum_layouts = enums::compute(program, resolution, &structs);
        let _ = &mut errors;
        let engine = Self {
            structs,
            enums: enum_layouts,
            enum_defs: enums,
        };
        (engine, errors)
    }

    pub fn struct_layout(&self, def: DefId) -> Option<&StructLayout> {
        self.structs.get(&def)
    }

    pub fn field(&self, def: DefId, index: u32) -> Option<&FieldLayout> {
        let index = usize::try_from(index).ok()?;
        self.structs.get(&def)?.fields.get(index)
    }

    pub fn is_enum(&self, def: DefId) -> bool {
        self.enum_defs.contains(&def)
    }

    pub fn enum_layout(&self, def: DefId) -> Option<&EnumLayout> {
        self.enums.get(&def)
    }

    pub fn enum_field(&self, def: DefId, variant: u32, field: u32) -> Option<&FieldLayout> {
        self.enums
            .get(&def)?
            .variants
            .get(usize::try_from(variant).ok()?)?
            .fields
            .get(usize::try_from(field).ok()?)
    }

    pub fn is_aggregate(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Array { .. } | Ty::Vector { .. } => true,
            Ty::Named(def) => {
                self.structs.contains_key(def)
                    || self.enums.get(def).is_some_and(|layout| layout.has_payload)
            }
            _ => false,
        }
    }

    pub fn size_of(&self, ty: &Ty) -> u64 {
        self.type_layout(ty, &mut BTreeSet::new()).0
    }

    pub fn align_of(&self, ty: &Ty) -> u64 {
        self.type_layout(ty, &mut BTreeSet::new()).1
    }

    fn type_layout(&self, ty: &Ty, visiting: &mut BTreeSet<DefId>) -> (u64, u64) {
        match ty {
            Ty::Int(kind) => (kind.size(), kind.size()),
            Ty::F32 => (4, 4),
            Ty::Bool => (1, 1),
            Ty::Vector { element, lanes } => (u64::from(*lanes).saturating_mul(element.size()), 16),
            Ty::F64
            | Ty::String
            | Ty::Ref(_)
            | Ty::MutRef(_)
            | Ty::Ptr(_)
            | Ty::Null
            | Ty::Fn { .. }
            | Ty::Any => (8, 8),
            Ty::Void | Ty::Never => (0, 1),
            Ty::Array {
                length: None,
                element: _,
            } => (16, 8),
            Ty::Array {
                length: Some(count),
                element,
            } => {
                let (size, align) = self.type_layout(element, visiting);
                (size.saturating_mul(*count), align)
            }
            Ty::Named(def) => {
                if let Some(layout) = self.structs.get(def) {
                    return (layout.size, layout.align);
                }
                if let Some(layout) = self.enums.get(def) {
                    return (layout.size, layout.align);
                }
                if self.enum_defs.contains(def) || !visiting.insert(*def) {
                    return (8, 8);
                }
                visiting.remove(def);
                (8, 8)
            }
        }
    }
}
