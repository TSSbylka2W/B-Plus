use super::super::{Lowerer, Storage};
use crate::ir::{MirConst, MirInstr};
use bpc_bir::RegId;
use bpc_parser::ast::{AssignOp, BinaryOp};
use bpc_typecheck::Ty;

impl Lowerer<'_> {
    pub(super) fn lower_enum_variant(
        &mut self,
        dest: RegId,
        enum_id: bpc_hir::EnumId,
        variant: u32,
        fields: &[RegId],
    ) {
        let Some(def) = self.hir.enum_item(enum_id).map(|item| item.def) else {
            return;
        };
        let Some(layout) = self.layouts.enum_layout(def).cloned() else {
            return;
        };
        if !layout.has_payload {
            self.emit_into(dest, |lower, dest| {
                lower.emit(MirInstr::Const {
                    dest,
                    value: MirConst::Int(u64::from(variant)),
                });
            });
            return;
        }
        let Storage::Slot(slot) = self.storage(dest) else {
            return;
        };
        let base = self.slot_address(slot);
        self.zero_at(base, layout.size);
        let tag = self.alloc_vreg(Ty::Int(bpc_typecheck::IntKind::U64));
        self.emit(MirInstr::Const {
            dest: tag,
            value: MirConst::Int(u64::from(variant)),
        });
        self.store_word(base, tag);
        for (index, field) in fields.iter().enumerate() {
            let Ok(field_index) = u32::try_from(index) else {
                continue;
            };
            let Some(field_layout) = self.layouts.enum_field(def, variant, field_index).cloned()
            else {
                continue;
            };
            let offset = i64::try_from(field_layout.offset).unwrap_or(i64::MAX);
            let address = self.offset_address(base, offset);
            let storage = self.storage(*field);
            self.store_value_at(address, storage, &field_layout.ty);
        }
    }

    pub(super) fn lower_assign_op(&mut self, dest: RegId, op: AssignOp, left: RegId, right: RegId) {
        if op == AssignOp::Assign {
            let dest_storage = self.storage(dest);
            let source_storage = self.storage(right);
            let ty = self.reg_type(dest);
            self.copy_storage(dest_storage, source_storage, &ty);
            return;
        }
        let Some(binary) = assign_binary(op) else {
            return;
        };
        let left = self.reg_vreg(left);
        let right = self.reg_vreg(right);
        self.emit_into(dest, |lower, dest| {
            lower.emit(MirInstr::Binary {
                dest,
                op: binary,
                left,
                right,
            });
        });
    }

    pub(super) fn lower_array(&mut self, dest: RegId, elements: &[RegId]) {
        let dest_storage = self.storage(dest);
        let Storage::Slot(slot) = dest_storage else {
            return;
        };
        let array_ty = self.reg_type(dest);
        let element_ty = match &array_ty {
            Ty::Array { element, .. } => (**element).clone(),
            _ => Ty::Any,
        };
        let stride = self.layouts.size_of(&element_ty);
        let base = self.slot_address(slot);
        for (index, element) in elements.iter().enumerate() {
            let offset = u64::try_from(index)
                .unwrap_or(u64::MAX)
                .saturating_mul(stride);
            let offset = i64::try_from(offset).unwrap_or(i64::MAX);
            let address = self.offset_address(base, offset);
            let storage = self.storage(*element);
            let element_ty = self.reg_type(*element);
            self.store_value_at(address, storage, &element_ty);
        }
    }

    pub(super) fn lower_array_repeat(&mut self, dest: RegId, element: RegId, count: u64) {
        let dest_storage = self.storage(dest);
        let Storage::Slot(slot) = dest_storage else {
            return;
        };
        let array_ty = self.reg_type(dest);
        let element_ty = match &array_ty {
            Ty::Array { element, .. } => (**element).clone(),
            _ => Ty::Any,
        };
        let stride = self.layouts.size_of(&element_ty);
        let total = count.saturating_mul(stride);
        let base = self.slot_address(slot);
        let element_vreg = self.reg_vreg(element);
        if self.const_vregs.get(&element_vreg).copied() == Some(0) {
            self.zero_at(base, total);
            return;
        }
        for index in 0..count {
            let offset = index.saturating_mul(stride);
            let offset = i64::try_from(offset).unwrap_or(i64::MAX);
            let address = self.offset_address(base, offset);
            let storage = self.storage(element);
            self.store_value_at(address, storage, &element_ty);
        }
    }

    pub(super) fn lower_struct(
        &mut self,
        dest: RegId,
        struct_id: bpc_hir::StructId,
        fields: &[(u32, RegId)],
    ) {
        let dest_storage = self.storage(dest);
        let Storage::Slot(slot) = dest_storage else {
            return;
        };
        let Some(item) = self.hir.structs.get(struct_id.index()) else {
            return;
        };
        let def = item.def;
        let base = self.slot_address(slot);
        let total = self.layouts.size_of(&Ty::Named(def));
        self.zero_at(base, total);
        for (index, value) in fields {
            let Some(layout) = self.layouts.field(def, *index).cloned() else {
                continue;
            };
            let offset = i64::try_from(layout.offset).unwrap_or(i64::MAX);
            let address = self.offset_address(base, offset);
            let storage = self.storage(*value);
            self.store_value_at(address, storage, &layout.ty);
        }
    }
}

fn assign_binary(op: AssignOp) -> Option<BinaryOp> {
    match op {
        AssignOp::AddAssign => Some(BinaryOp::Add),
        AssignOp::SubtractAssign => Some(BinaryOp::Subtract),
        AssignOp::MultiplyAssign => Some(BinaryOp::Multiply),
        AssignOp::DivideAssign => Some(BinaryOp::Divide),
        AssignOp::RemainderAssign => Some(BinaryOp::Remainder),
        AssignOp::BitAndAssign => Some(BinaryOp::BitAnd),
        AssignOp::BitOrAssign => Some(BinaryOp::BitOr),
        AssignOp::BitXorAssign => Some(BinaryOp::BitXor),
        AssignOp::ShiftLeftAssign => Some(BinaryOp::ShiftLeft),
        AssignOp::ShiftRightAssign => Some(BinaryOp::ShiftRight),
        AssignOp::Assign => None,
    }
}
