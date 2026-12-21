use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_stream_fusion_ops::ValueFacts;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;

fn is_compare(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual
    )
}

fn i64_ty(function: &MirFunction, reg: MirVReg) -> bool {
    function
        .vregs
        .get(reg.index())
        .is_some_and(|info| info.ty == Ty::Int(IntKind::I64))
}

fn same_key(left: MirVReg, right: MirVReg, facts: &ValueFacts) -> bool {
    facts.key(left) == facts.key(right)
}

pub fn compare_defs(
    function: &MirFunction,
    defs: &[u32],
) -> HashMap<MirVReg, (BinaryOp, MirVReg, MirVReg)> {
    let mut compares = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            let MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } = instr
            else {
                continue;
            };
            if is_compare(*op) && defs.get(dest.index()).copied() == Some(1) {
                compares.insert(*dest, (*op, *left, *right));
            }
        }
    }
    compares
}

pub fn select_tropical(
    function: &MirFunction,
    instr: &MirInstr,
    compares: &HashMap<MirVReg, (BinaryOp, MirVReg, MirVReg)>,
    facts: &ValueFacts,
) -> Option<(bool, [MirVReg; 2])> {
    let MirInstr::Select {
        dest,
        condition,
        then_value,
        else_value,
    } = instr
    else {
        return None;
    };
    if !i64_ty(function, *dest) || !i64_ty(function, *then_value) || !i64_ty(function, *else_value)
    {
        return None;
    }
    let &(op, left, right) = compares.get(condition)?;
    if !i64_ty(function, left) || !i64_ty(function, right) {
        return None;
    }
    let forward = same_key(*then_value, left, facts) && same_key(*else_value, right, facts);
    let reverse = same_key(*then_value, right, facts) && same_key(*else_value, left, facts);
    let is_min = match op {
        BinaryOp::Less | BinaryOp::LessEqual if forward => true,
        BinaryOp::Greater | BinaryOp::GreaterEqual if forward => false,
        BinaryOp::Less | BinaryOp::LessEqual if reverse => false,
        BinaryOp::Greater | BinaryOp::GreaterEqual if reverse => true,
        _ => return None,
    };
    Some((is_min, [left, right]))
}
