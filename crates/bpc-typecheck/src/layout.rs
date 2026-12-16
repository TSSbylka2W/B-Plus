mod attrs;
mod builder;
pub mod gpu;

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
    pub fields: Vec<FieldLayout>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LayoutEngine {
    structs: BTreeMap<DefId, StructLayout>,
    enums: BTreeSet<DefId>,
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
        let (structs, errors) = builder.finish();
        let engine = Self { structs, enums };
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
        self.enums.contains(&def)
    }

    pub fn is_aggregate(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Array { .. } => true,
            Ty::Named(def) => self.structs.contains_key(def),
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
                if self.enums.contains(def) || !visiting.insert(*def) {
                    return (8, 8);
                }
                visiting.remove(def);
                (8, 8)
            }
        }
    }
}
