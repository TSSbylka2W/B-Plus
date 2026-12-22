use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirConst, MirFunction, MirInstr, MirSlot};
use crate::opt_lut_synth::Candidate;
use crate::opt_string_cfg::{new_vreg, vtype};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;

fn condition_key(
    condition: MirVReg,
    consts: &HashMap<MirVReg, i64>,
    binaries: &HashMap<MirVReg, (BinaryOp, MirVReg, MirVReg)>,
) -> Option<i64> {
    let (op, left, right) = *binaries.get(&condition)?;
    if op != BinaryOp::Equal {
        return None;
    }
    consts
        .get(&right)
        .or_else(|| consts.get(&left))
        .copied()
        .filter(|key| (0..=15).contains(key))
}

fn table_values(
    candidate: &Candidate,
    consts: &HashMap<MirVReg, i64>,
    binaries: &HashMap<MirVReg, (BinaryOp, MirVReg, MirVReg)>,
) -> Option<[u8; 16]> {
    let fallback = *consts.get(&candidate.fallback)?;
    if !(0..=255).contains(&fallback) {
        return None;
    }
    let mut table = [u8::try_from(fallback).ok()?; 16];
    let mut keys = Vec::with_capacity(candidate.steps.len());
    let mut values = Vec::with_capacity(candidate.steps.len());
    for step in &candidate.steps {
        let value = *consts.get(&step.then_value)?;
        if !(0..=255).contains(&value) {
            return None;
        }
        keys.push(u8::try_from(condition_key(step.condition, consts, binaries)?).ok()?);
        values.push(u8::try_from(value).ok()?);
    }
    for (index, cell) in table.iter_mut().enumerate() {
        let input = u8::try_from(index).ok()?;
        for (step_index, &key) in keys.iter().enumerate() {
            if key == input {
                *cell = values[step_index];
                break;
            }
        }
    }
    Some(table)
}

fn add_slot(function: &mut MirFunction, bytes: u32, align: u32) -> MirSlotId {
    let id = MirSlotId::new(function.slots.len());
    function.slots.push(MirSlot {
        bytes,
        align,
        unique: false,
        disjoint: false,
    });
    id
}

fn emit_slot_addr(function: &mut MirFunction, out: &mut Vec<MirInstr>, slot: MirSlotId) -> MirVReg {
    let dest = new_vreg(function, Ty::Int(IntKind::U64));
    out.push(MirInstr::SlotAddr { dest, slot });
    dest
}

fn emit_const_byte(function: &mut MirFunction, out: &mut Vec<MirInstr>, value: u8) -> MirVReg {
    let dest = new_vreg(function, Ty::Int(IntKind::U8));
    out.push(MirInstr::Const {
        dest,
        value: MirConst::Int(u64::from(value)),
    });
    dest
}

fn emit_table(function: &mut MirFunction, out: &mut Vec<MirInstr>, table: [u8; 16]) -> MirVReg {
    let slot = add_slot(function, 16, 16);
    let base = emit_slot_addr(function, out, slot);
    for (index, byte) in table.into_iter().enumerate() {
        let address = new_vreg(function, Ty::Int(IntKind::U64));
        let offset = i64::try_from(index).unwrap_or(0);
        out.push(MirInstr::Offset {
            dest: address,
            base,
            bytes: offset,
        });
        let value = emit_const_byte(function, out, byte);
        out.push(MirInstr::Store {
            address,
            value,
            ty: Ty::Int(IntKind::U8),
        });
    }
    base
}

pub fn apply_candidate(
    function: &mut MirFunction,
    block_index: usize,
    candidate: &Candidate,
) -> bool {
    let Some(block) = function.blocks.get(block_index) else {
        return false;
    };
    let mut consts = HashMap::new();
    let mut binaries = HashMap::new();
    for instr in &block.instrs {
        match instr {
            MirInstr::Const {
                dest,
                value: MirConst::Int(bits),
            } => {
                consts.insert(*dest, bits.cast_signed());
            }
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } => {
                binaries.insert(*dest, (*op, *left, *right));
            }
            _ => {}
        }
    }
    let Some(table) = table_values(candidate, &consts, &binaries) else {
        return false;
    };
    let result_ty = vtype(function, candidate.dest).clone();
    if !matches!(result_ty, Ty::Int(_)) {
        return false;
    }
    let lut_ty = Ty::Array {
        length: Some(16),
        element: Box::new(Ty::Int(IntKind::U8)),
    };
    let mut out = Vec::new();
    let table_addr = emit_table(function, &mut out, table);
    let data_slot = add_slot(function, 16, 16);
    let data_addr = emit_slot_addr(function, &mut out, data_slot);
    out.push(MirInstr::Zero {
        address: data_addr,
        bytes: 16,
    });
    out.push(MirInstr::Store {
        address: data_addr,
        value: candidate.source,
        ty: Ty::Int(IntKind::U8),
    });
    let out_slot = add_slot(function, 16, 16);
    let out_addr = emit_slot_addr(function, &mut out, out_slot);
    out.push(MirInstr::ShuffleLut {
        dest: out_addr,
        data: data_addr,
        table: table_addr,
        ty: lut_ty,
    });
    let loaded = new_vreg(function, Ty::Int(IntKind::U8));
    out.push(MirInstr::Load {
        dest: loaded,
        address: out_addr,
        ty: Ty::Int(IntKind::U8),
    });
    out.push(MirInstr::Cast {
        dest: candidate.dest,
        operand: loaded,
        target: result_ty,
    });
    let Some(target_block) = function.blocks.get_mut(block_index) else {
        return false;
    };
    if target_block.instrs.get(candidate.position).is_none() {
        return false;
    }
    target_block
        .instrs
        .splice(candidate.position..=candidate.position, out);
    true
}
