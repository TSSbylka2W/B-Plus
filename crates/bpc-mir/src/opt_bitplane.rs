use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt::defined_vreg;
use crate::opt_bitplane_sym::Value;
use crate::opt_bitplane_vec::{VectorBinaryInfo, VectorCompareInfo, VectorUnaryInfo};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;
use std::collections::HashMap;

pub struct BlockState {
    pub ptr_slot: HashMap<MirVReg, usize>,
    pub slot_ptr: HashMap<usize, MirVReg>,
    pub slot_value: HashMap<usize, Value>,
    pub value_slot: HashMap<Value, usize>,
    pub next_id: u64,
    nots: HashMap<MirVReg, MirVReg>,
    pub changed: bool,
}

enum ScalarAction {
    DoubleNot { dest: MirVReg, source: MirVReg },
    ConstFold { dest: MirVReg, value: u64 },
    RecordNot { dest: MirVReg, operand: MirVReg },
}

enum Action {
    Keep,
    Slot {
        dest: MirVReg,
        slot: usize,
    },
    PtrCopy {
        dest: MirVReg,
        source: MirVReg,
    },
    WritePtr(MirVReg),
    Zero {
        address: MirVReg,
        bytes: u64,
    },
    Copy {
        dest: MirVReg,
        source: MirVReg,
        bytes: u64,
    },
    Invalidate,
    Unary(VectorUnaryInfo),
    Binary(VectorBinaryInfo),
    Compare(VectorCompareInfo),
}

pub fn fold_bitplane(function: &mut MirFunction) -> bool {
    let mut changed = false;
    for block_index in 0..function.blocks.len() {
        let instrs = std::mem::take(&mut function.blocks[block_index].instrs);
        let mut state = BlockState::new();
        let mut kept = Vec::with_capacity(instrs.len());
        for instr in instrs {
            state.process(function, instr, &mut kept);
        }
        if state.changed {
            changed = true;
        }
        function.blocks[block_index].instrs = kept;
    }
    changed
}

impl BlockState {
    fn new() -> Self {
        Self {
            ptr_slot: HashMap::new(),
            slot_ptr: HashMap::new(),
            slot_value: HashMap::new(),
            value_slot: HashMap::new(),
            next_id: 1,
            nots: HashMap::new(),
            changed: false,
        }
    }

    fn scalar_action(&self, function: &MirFunction, instr: &MirInstr) -> Option<ScalarAction> {
        match instr {
            MirInstr::Unary {
                dest,
                op: UnaryOp::BitNot,
                operand,
            } if is_int_vreg(function, *operand) => Some(self.nots.get(operand).copied().map_or(
                ScalarAction::RecordNot {
                    dest: *dest,
                    operand: *operand,
                },
                |source| ScalarAction::DoubleNot {
                    dest: *dest,
                    source,
                },
            )),
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } if matches!(op, BinaryOp::BitXor | BinaryOp::BitAnd | BinaryOp::BitOr)
                && is_int_vreg(function, *left) =>
            {
                let complement = self.nots.get(left).copied() == Some(*right)
                    || self.nots.get(right).copied() == Some(*left);
                complement.then(|| ScalarAction::ConstFold {
                    dest: *dest,
                    value: if *op == BinaryOp::BitAnd { 0 } else { u64::MAX },
                })
            }
            _ => None,
        }
    }

    fn process(&mut self, function: &mut MirFunction, instr: MirInstr, out: &mut Vec<MirInstr>) {
        if let Some(dest) = defined_vreg(&instr) {
            self.redefine_pointer(dest);
            self.nots.remove(&dest);
            self.nots.retain(|_, inner| *inner != dest);
        }
        match self.scalar_action(function, &instr) {
            Some(ScalarAction::DoubleNot { dest, source }) => {
                self.changed = true;
                out.push(MirInstr::Copy { dest, source });
                return;
            }
            Some(ScalarAction::ConstFold { dest, value }) => {
                self.changed = true;
                out.push(MirInstr::Const {
                    dest,
                    value: MirConst::Int(value),
                });
                return;
            }
            Some(ScalarAction::RecordNot { dest, operand }) => {
                self.nots.insert(dest, operand);
                out.push(instr);
                return;
            }
            None => {}
        }
        let action = Self::plan(&instr);
        match action {
            Action::Keep => out.push(instr),
            Action::Slot { dest, slot } => {
                self.ptr_slot.insert(dest, slot);
                self.slot_ptr.insert(slot, dest);
                out.push(instr);
            }
            Action::PtrCopy { dest, source } => {
                if let Some(&slot) = self.ptr_slot.get(&source) {
                    self.ptr_slot.insert(dest, slot);
                    self.slot_ptr.insert(slot, dest);
                }
                out.push(instr);
            }
            Action::WritePtr(address) => {
                self.record_write(address);
                out.push(instr);
            }
            Action::Zero { address, bytes } => {
                self.record_zero(function, address, bytes);
                out.push(instr);
            }
            Action::Copy {
                dest,
                source,
                bytes,
            } => {
                self.record_copy(function, dest, source, bytes);
                out.push(instr);
            }
            Action::Invalidate => {
                self.invalidate_all();
                out.push(instr);
            }
            Action::Unary(info) => self.process_vector_unary(function, &info, instr, out),
            Action::Binary(info) => self.process_vector_binary(function, &info, instr, out),
            Action::Compare(info) => self.process_vector_compare(&info, instr, out),
        }
    }

    fn plan(instr: &MirInstr) -> Action {
        match instr {
            MirInstr::SlotAddr { dest, slot } => Action::Slot {
                dest: *dest,
                slot: slot.index(),
            },
            MirInstr::Copy { dest, source } => Action::PtrCopy {
                dest: *dest,
                source: *source,
            },
            MirInstr::Zero { address, bytes } => Action::Zero {
                address: *address,
                bytes: *bytes,
            },
            MirInstr::Store { address, .. }
            | MirInstr::StoreBe { address, .. }
            | MirInstr::ShuffleLut { dest: address, .. } => Action::WritePtr(*address),
            MirInstr::MemCopy {
                dest,
                source,
                bytes,
            } => Action::Copy {
                dest: *dest,
                source: *source,
                bytes: *bytes,
            },
            MirInstr::Call { .. } | MirInstr::Opaque { .. } => Action::Invalidate,
            MirInstr::VectorUnary {
                dest,
                op,
                operand,
                ty,
            } => Action::Unary(VectorUnaryInfo {
                dest: *dest,
                op: *op,
                operand: *operand,
                ty: ty.clone(),
            }),
            MirInstr::VectorBinary {
                dest,
                op,
                left,
                right,
                ty,
            } => Action::Binary(VectorBinaryInfo {
                dest: *dest,
                op: *op,
                left: *left,
                right: *right,
                ty: ty.clone(),
            }),
            MirInstr::VectorSimd { dest, .. } => Action::WritePtr(*dest),
            MirInstr::VectorCompare {
                dest,
                op,
                left,
                right,
                ty,
            } => Action::Compare(VectorCompareInfo {
                dest: *dest,
                op: *op,
                left: *left,
                right: *right,
                ty: ty.clone(),
            }),
            _ => Action::Keep,
        }
    }
}

fn is_int_vreg(function: &MirFunction, reg: MirVReg) -> bool {
    matches!(
        function.vregs.get(reg.index()).map(|info| &info.ty),
        Some(Ty::Int(_))
    )
}
