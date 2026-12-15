use super::{Lowerer, Storage};
use crate::ids::MirVReg;
use crate::ir::{MirConst, MirInstr};
use bpc_bir::{BirConst, BirInstr, RegId};
use bpc_parser::ast::{AssignOp, BinaryOp, UnaryOp};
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
            } => self.lower_binary(*dest, *op, *left, *right),
            BirInstr::Unary { dest, op, operand } => self.lower_unary(*dest, *op, *operand),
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
            } => self.lower_cast(*dest, *operand, target),
            BirInstr::FunctionRef { dest, function } => self.lower_function_ref(*dest, *function),
            BirInstr::Call { dest, callee, args } => self.lower_call(*dest, *callee, args),
            BirInstr::EnumVariant { dest, variant, .. } => {
                self.lower_enum_variant(*dest, *variant);
            }
            BirInstr::EnumTag { dest, value } => self.lower_enum_tag(*dest, *value),
            BirInstr::Array { dest, elements } => self.lower_array(*dest, elements),
            BirInstr::Struct {
                dest,
                struct_id,
                fields,
            } => self.lower_struct(*dest, *struct_id, fields),
            BirInstr::Load { dest, place } => self.lower_load_place(place, *dest),
            BirInstr::AddressOf { dest, place } => self.lower_address_of(*dest, place),
            BirInstr::Store { place, value } => self.lower_store_place(place, *value),
            BirInstr::LoadGlobal { dest, global } => self.lower_load_global(*global, *dest),
            BirInstr::StoreGlobal { global, value } => self.lower_store_global(*global, *value),
            BirInstr::ReadEvent { dest, events } => self.lower_read_event(*dest, events),
            BirInstr::Opaque { dest, name, def } => self.lower_opaque(*dest, name, *def),
        }
    }

    fn lower_binary(&mut self, dest: RegId, op: BinaryOp, left: RegId, right: RegId) {
        let left = self.reg_vreg(left);
        let right = self.reg_vreg(right);
        self.emit_into(dest, |lower, dest| {
            lower.emit(MirInstr::Binary {
                dest,
                op,
                left,
                right,
            });
        });
    }

    fn lower_unary(&mut self, dest: RegId, op: UnaryOp, operand: RegId) {
        let operand = self.reg_vreg(operand);
        self.emit_into(dest, |lower, dest| {
            lower.emit(MirInstr::Unary { dest, op, operand });
        });
    }

    fn lower_cast(&mut self, dest: RegId, operand: RegId, target: &Ty) {
        let operand = self.reg_vreg(operand);
        let target = target.clone();
        self.emit_into(dest, |lower, dest| {
            lower.emit(MirInstr::Cast {
                dest,
                operand,
                target,
            });
        });
    }

    fn lower_function_ref(&mut self, dest: RegId, function: bpc_hir::FunctionId) {
        self.emit_into(dest, |lower, dest| {
            lower.emit(MirInstr::FuncAddr { dest, function });
        });
    }

    fn lower_enum_variant(&mut self, dest: RegId, variant: u32) {
        self.emit_into(dest, |lower, dest| {
            lower.emit(MirInstr::Const {
                dest,
                value: MirConst::Int(u64::from(variant)),
            });
        });
    }

    fn lower_enum_tag(&mut self, dest: RegId, value: RegId) {
        let source = self.reg_vreg(value);
        self.emit_into(dest, |lower, dest| {
            lower.emit(MirInstr::Copy { dest, source });
        });
    }

    fn lower_address_of(&mut self, dest: RegId, place: &bpc_bir::Place) {
        let Some((address, _)) = self.place_address(place) else {
            return;
        };
        self.emit_into(dest, |lower, dest| {
            lower.emit(MirInstr::Copy {
                dest,
                source: address,
            });
        });
    }

    fn lower_read_event(&mut self, dest: RegId, events: &[String]) {
        let events = events.to_vec();
        self.emit_into(dest, |lower, dest| {
            lower.emit(MirInstr::ReadEvent { dest, events });
        });
    }

    fn lower_opaque(&mut self, dest: RegId, name: &str, def: Option<bpc_resolver::DefId>) {
        let name = name.to_owned();
        self.emit_into(dest, |lower, dest| {
            lower.emit(MirInstr::Opaque { dest, name, def });
        });
    }

    fn emit_into(&mut self, dest: RegId, build: impl FnOnce(&mut Self, MirVReg)) {
        let storage = self.storage(dest);
        match storage {
            Storage::Reg(vreg) => build(self, vreg),
            Storage::Slot(slot) => {
                let ty = self.reg_type(dest);
                let temp = self.alloc_vreg(ty);
                build(self, temp);
                let address = self.slot_address(slot);
                self.emit(MirInstr::Store {
                    address,
                    value: temp,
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
        self.emit_into(dest, |lower, dest| {
            lower.emit(MirInstr::Const {
                dest,
                value: lowered,
            });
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

    fn lower_call(&mut self, dest: RegId, callee: RegId, args: &[RegId]) {
        let callee_vreg = self.reg_vreg(callee);
        let mut lowered_args = Vec::with_capacity(args.len());
        for arg in args {
            let ty = self.reg_type(*arg);
            let vreg = if self.layouts.is_aggregate(&ty) {
                match self.storage(*arg) {
                    Storage::Reg(vreg) => vreg,
                    Storage::Slot(slot) => self.slot_address(slot),
                }
            } else {
                self.reg_vreg(*arg)
            };
            lowered_args.push(vreg);
        }
        let dest_ty = self.reg_type(dest);
        if self.layouts.is_aggregate(&dest_ty) {
            let sret = match self.storage(dest) {
                Storage::Reg(vreg) => Some(vreg),
                Storage::Slot(slot) => Some(self.slot_address(slot)),
            };
            self.emit(MirInstr::Call {
                dest: None,
                callee: callee_vreg,
                args: lowered_args,
                sret,
            });
            return;
        }
        self.emit_into(dest, |lower, dest| {
            lower.emit(MirInstr::Call {
                dest: Some(dest),
                callee: callee_vreg,
                args: lowered_args,
                sret: None,
            });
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
