use super::super::{Lowerer, Storage};
use crate::ir::MirInstr;
use bpc_bir::RegId;
use bpc_parser::ast::{AssignOp, BinaryOp};
use bpc_typecheck::Ty;

impl Lowerer<'_> {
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
