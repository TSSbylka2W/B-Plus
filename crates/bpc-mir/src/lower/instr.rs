mod instr_aggregate;

use super::{Lowerer, Storage};
use crate::ir::{MirConst, MirInstr};
use bpc_bir::{BirConst, BirInstr, RegId};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;

fn reinterpret_bytes(source: &Ty, target: &Ty) -> Option<u64> {
    let pair = matches!(source, Ty::Vector { .. } | Ty::Array { .. })
        && matches!(target, Ty::Vector { .. } | Ty::Array { .. });
    let bytes = target.fixed_bytes()?;
    if pair && bytes > 0 && source.fixed_bytes() == Some(bytes) {
        Some(bytes)
    } else {
        None
    }
}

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
            BirInstr::EnumVariant {
                dest,
                enum_id,
                variant,
                fields,
            } => {
                self.lower_enum_variant(*dest, *enum_id, *variant, fields);
            }
            BirInstr::EnumTag { dest, value } => self.lower_enum_tag(*dest, *value),
            BirInstr::Array { dest, elements } => self.lower_array(*dest, elements),
            BirInstr::Slice {
                dest,
                place,
                length,
            } => self.lower_slice(*dest, place, *length),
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
        let ty = self.reg_type(left);
        if ty.is_vector() {
            let left_address = self.storage_address(self.storage(left));
            let right_address = self.storage_address(self.storage(right));
            if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) {
                let dest = self.reg_vreg(dest);
                self.emit(MirInstr::VectorCompare {
                    dest,
                    op,
                    left: left_address,
                    right: right_address,
                    ty,
                });
                return;
            }
            let dest = self.storage_address(self.storage(dest));
            self.emit(MirInstr::VectorBinary {
                dest,
                op,
                left: left_address,
                right: right_address,
                ty,
            });
            return;
        }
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
        let ty = self.reg_type(operand);
        if ty.is_vector() && op == UnaryOp::BitNot {
            let operand = self.storage_address(self.storage(operand));
            let dest = self.storage_address(self.storage(dest));
            self.emit(MirInstr::VectorUnary {
                dest,
                op,
                operand,
                ty,
            });
            return;
        }
        let operand = self.reg_vreg(operand);
        self.emit_into(dest, |lower, dest| {
            lower.emit(MirInstr::Unary { dest, op, operand });
        });
    }

    fn lower_cast(&mut self, dest: RegId, operand: RegId, target: &Ty) {
        let source_ty = self.reg_type(operand);
        if let Some(bytes) = reinterpret_bytes(&source_ty, target) {
            let dest = self.storage_address(self.storage(dest));
            let source = self.storage_address(self.storage(operand));
            self.emit(MirInstr::MemCopy {
                dest,
                source,
                bytes,
            });
            return;
        }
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

    fn lower_enum_variant(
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

    fn lower_enum_tag(&mut self, dest: RegId, value: RegId) {
        let ty = self.reg_type(value);
        if self.layouts.is_aggregate(&ty) {
            let address = match self.storage(value) {
                Storage::Slot(slot) => self.slot_address(slot),
                Storage::Reg(vreg) => vreg,
            };
            let tag = self.load_word(address);
            self.emit_into(dest, |lower, dest| {
                lower.emit(MirInstr::Copy { dest, source: tag });
            });
            return;
        }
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
}
