use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt_string_cfg::{instr_uses, term_uses};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

pub fn definition_counts(function: &MirFunction) -> Vec<u32> {
    let mut counts = vec![0_u32; function.vregs.len()];
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr)
                && let Some(slot) = counts.get_mut(dest.index())
            {
                *slot = slot.saturating_add(1);
            }
        }
    }
    counts
}

pub fn use_counts(function: &MirFunction) -> Vec<u32> {
    let mut counts = vec![0_u32; function.vregs.len()];
    for block in &function.blocks {
        for instr in &block.instrs {
            for reg in instr_uses(instr) {
                if let Some(slot) = counts.get_mut(reg.index()) {
                    *slot = slot.saturating_add(1);
                }
            }
        }
        for reg in term_uses(block.terminator.as_ref()) {
            if let Some(slot) = counts.get_mut(reg.index()) {
                *slot = slot.saturating_add(1);
            }
        }
    }
    counts
}

pub fn is_i64(function: &MirFunction, reg: MirVReg) -> bool {
    function
        .vregs
        .get(reg.index())
        .is_some_and(|info| info.ty == Ty::Int(IntKind::I64))
}

pub fn slice_op(op: BinaryOp) -> Option<&'static str> {
    Some(match op {
        BinaryOp::Add => "+",
        BinaryOp::Subtract => "-",
        BinaryOp::Multiply => "*",
        BinaryOp::BitAnd => "&",
        BinaryOp::BitOr => "|",
        BinaryOp::BitXor => "^",
        BinaryOp::ShiftLeft => "<<",
        BinaryOp::ShiftRight => ">>",
        _ => return None,
    })
}

pub fn eligible(function: &MirFunction, defs: &[u32], instr: &MirInstr) -> bool {
    let Some(dest) = crate::opt::defined_vreg(instr) else {
        return false;
    };
    if defs.get(dest.index()).copied() != Some(1) || !is_i64(function, dest) {
        return false;
    }
    match instr {
        MirInstr::Const {
            value: MirConst::Int(bits),
            ..
        } => bits.cast_signed() != i64::MIN,
        MirInstr::Binary {
            op, left, right, ..
        } => slice_op(*op).is_some() && is_i64(function, *left) && is_i64(function, *right),
        _ => false,
    }
}
