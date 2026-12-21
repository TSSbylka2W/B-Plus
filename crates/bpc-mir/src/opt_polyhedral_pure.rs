use crate::ids::MirVReg;
use crate::ir::{MirInstr, MirTerminator};
use crate::opt::defined_vreg;
use crate::opt_stream_fusion_ops::collect_uses;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use std::collections::HashSet;

pub fn pure_instruction(instr: &MirInstr) -> bool {
    match instr {
        MirInstr::Const { .. }
        | MirInstr::Copy { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Offset { .. }
        | MirInstr::Index { .. }
        | MirInstr::Select { .. } => true,
        MirInstr::Binary { op, .. } => !matches!(op, BinaryOp::Divide | BinaryOp::Remainder),
        MirInstr::Unary { op, .. } => {
            matches!(op, UnaryOp::Negate | UnaryOp::Not | UnaryOp::BitNot)
        }
        _ => false,
    }
}

pub fn instrs_uses(instrs: &[MirInstr]) -> HashSet<MirVReg> {
    let mut uses = HashSet::new();
    for instr in instrs {
        collect_uses(instr, &mut uses);
    }
    uses
}

pub fn instrs_defs(instrs: &[MirInstr]) -> HashSet<MirVReg> {
    let mut defs = HashSet::new();
    for instr in instrs {
        if let Some(dest) = defined_vreg(instr) {
            defs.insert(dest);
        }
    }
    defs
}

pub fn terminator_uses(terminator: Option<&MirTerminator>) -> HashSet<MirVReg> {
    let mut uses = HashSet::new();
    match terminator {
        Some(MirTerminator::Branch { condition, .. }) => {
            uses.insert(*condition);
        }
        Some(MirTerminator::Return(Some(value))) => {
            uses.insert(*value);
        }
        _ => {}
    }
    uses
}
