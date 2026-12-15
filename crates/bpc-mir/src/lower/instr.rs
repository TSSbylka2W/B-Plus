use super::{Lowerer, Storage};
use crate::ir::{MirConst, MirInstr};
use bpc_bir::{BirConst, BirInstr, RegId};
use bpc_parser::ast::{AssignOp, BinaryOp};
use bpc_typecheck::Ty;

impl Lowerer<'_> {
    pub fn lower_instr(&mut self, instr: &BirInstr) {
        match instr {
            BirInstr::Const { dest, value } => self.lower_const(*dest, value),
            BirInstr::Copy { dest, source } => {
                let dest_storage = self.storage(*dest);
                let source_storage = self.storage(*source);
                let ty = self.reg_type(*dest);
                self.copy_storage(dest_storage, source_storage, &ty);
            }
            BirInstr::Binary {
                dest,
                op,
                left,
                right,
            } => {
                let dest = self.reg_vreg(*dest);
                let left = self.reg_vreg(*left);
                let right = self.reg_vreg(*right);
                self.emit(MirInstr::Binary {
                    dest,
                    op: *op,
                    left,
                    right,
                });
            }
            BirInstr::Unary { dest, op, operand } => {
                let dest = self.reg_vreg(*dest);
                let operand = self.reg_vreg(*operand);
                self.emit(MirInstr::Unary {
                    dest,
                    op: *op,
                    operand,
                });
            }
            BirInstr::AssignOp {
                dest,
                op,
                left,
                right,
            } => self.lower_assign_op(*dest, *op, *left, *right),
            BirInstr::Cast {
                dest,
                operand,
                target,
            } => {
                let dest = self.reg_vreg(*dest);
                let operand = self.reg_vreg(*operand);
                self.emit(MirInstr::Cast {
                    dest,
                    operand,
                    target: target.clone(),
                });
            }
            BirInstr::FunctionRef { dest, function } => {
                let dest = self.reg_vreg(*dest);
                self.emit(MirInstr::FuncAddr {
                    dest,
                    function: *function,
                });
            }
            BirInstr::Call { dest, callee, args } => {
                self.lower_call(*dest, *callee, args);
            }
            BirInstr::EnumVariant { dest, variant, .. } => {
                let dest = self.reg_vreg(*dest);
                self.emit(MirInstr::Const {
                    dest,
                    value: MirConst::Int(u64::from(*variant)),
                });
            }
            BirInstr::EnumTag { dest, value } => {
                let dest = self.reg_vreg(*dest);
                let source = self.reg_vreg(*value);
                self.emit(MirInstr::Copy { dest, source });
            }
            BirInstr::Array { dest, elements } => self.lower_array(*dest, elements),
            BirInstr::Struct {
                dest,
                struct_id,
                fields,
            } => self.lower_struct(*dest, *struct_id, fields),
            BirInstr::Load { dest, place } => self.lower_load_place(place, *dest),
            BirInstr::Store { place, value } => self.lower_store_place(place, *value),
            BirInstr::LoadGlobal { dest, global } => self.lower_load_global(*global, *dest),
            BirInstr::StoreGlobal { global, value } => self.lower_store_global(*global, *value),
            BirInstr::ReadEvent { dest, events } => {
                let dest = self.reg_vreg(*dest);
                self.emit(MirInstr::ReadEvent {
                    dest,
                    events: events.clone(),
                });
            }
            BirInstr::Opaque { dest, name, def } => {
                let dest = self.reg_vreg(*dest);
                self.emit(MirInstr::Opaque {
                    dest,
                    name: name.clone(),
                    def: *def,
                });
            }
        }
    }

    fn lower_const(&mut self, dest: RegId, value: &BirConst) {
        let lowered = match value {
            BirConst::Int(value) => MirConst::Int(u64::try_from(*value).unwrap_or(u64::MAX)),
            BirConst::Bool(value) => MirConst::Int(u64::from(*value)),
            BirConst::Float(value) => MirConst::Float(value.clone()),
            BirConst::String(value) => MirConst::String(value.clone()),
            BirConst::Char(value) => MirConst::Char(value.clone()),
            BirConst::Byte(value) => MirConst::Byte(value.clone()),
            BirConst::ByteString(value) => MirConst::ByteString(value.clone()),
            BirConst::Null => MirConst::Null,
        };
        let dest = self.reg_vreg(dest);
        self.emit(MirInstr::Const {
            dest,
            value: lowered,
        });
    }

    fn lower_assign_op(&mut self, dest: RegId, op: AssignOp, left: RegId, right: RegId) {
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
        let dest = self.reg_vreg(dest);
        let left = self.reg_vreg(left);
        let right = self.reg_vreg(right);
        self.emit(MirInstr::Binary {
            dest,
            op: binary,
            left,
            right,
        });
    }

    fn lower_call(&mut self, dest: RegId, callee: RegId, args: &[RegId]) {
        let callee_vreg = self.reg_vreg(callee);
        let mut lowered_args = Vec::with_capacity(args.len());
        for arg in args {
            let vreg = match self.storage(*arg) {
                Storage::Reg(vreg) => vreg,
                Storage::Slot(slot) => self.slot_address(slot),
            };
            lowered_args.push(vreg);
        }
        let dest_storage = self.storage(dest);
        let (dest_vreg, sret) = match dest_storage {
            Storage::Reg(vreg) => (Some(vreg), None),
            Storage::Slot(slot) => (None, Some(self.slot_address(slot))),
        };
        self.emit(MirInstr::Call {
            dest: dest_vreg,
            callee: callee_vreg,
            args: lowered_args,
            sret,
        });
    }

    fn lower_array(&mut self, dest: RegId, elements: &[RegId]) {
        let dest_storage = self.storage(dest);
        let Storage::Slot(slot) = dest_storage else {
            return;
        };
        let array_ty = self.reg_type(dest);
        let element_ty = match &array_ty {
            Ty::Array { element, .. } => (**element).clone(),
            _ => Ty::Any,
        };
        let words = self.layouts.words_of(&element_ty);
        let base = self.slot_address(slot);
        for (index, element) in elements.iter().enumerate() {
            let offset = i64::try_from(index)
                .unwrap_or(i64::MAX)
                .saturating_mul(i64::from(words) * 8);
            let address = self.offset_address(base, offset);
            let storage = self.storage(*element);
            let element_words = self.layouts.words_of(&self.reg_type(*element));
            self.store_value_at(address, storage, element_words);
        }
    }

    fn lower_struct(&mut self, dest: RegId, struct_id: bpc_hir::StructId, fields: &[(u32, RegId)]) {
        let dest_storage = self.storage(dest);
        let Storage::Slot(slot) = dest_storage else {
            return;
        };
        let Some(item) = self.hir.structs.get(struct_id.index()) else {
            return;
        };
        let def = item.def;
        let base = self.slot_address(slot);
        let total = self.layouts.words_of(&Ty::Named(def));
        self.zero_at(base, total);
        for (index, value) in fields {
            let Some(layout) = self.layouts.field(def, *index).cloned() else {
                continue;
            };
            let address = self.offset_address(base, i64::from(layout.offset_words) * 8);
            let storage = self.storage(*value);
            let words = self.layouts.words_of(&layout.ty);
            self.store_value_at(address, storage, words);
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
