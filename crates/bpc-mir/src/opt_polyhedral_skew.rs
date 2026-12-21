use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_polyhedral_affine::{Affine, Symbol};
use crate::opt_polyhedral_emit::{add_block, emit_binary, emit_const, push_copy};
use crate::opt_polyhedral_nest::{Level, Nest};
use bpc_parser::ast::BinaryOp;

pub fn try_skew(function: &mut MirFunction, nest: &Nest) -> bool {
    let (Some(outer), Some(inner)) = (nest.levels.first(), nest.levels.last()) else {
        return false;
    };
    if nest.levels.len() != 2 {
        return false;
    }
    if inner.start_affine.as_constant() != Some(0) {
        return false;
    }
    if inner.end_affine.coefficient(Symbol::Index(0)) != 1
        || inner.end_affine.constant_value() != 0
        || !only_outer_index(&inner.end_affine)
    {
        return false;
    }
    if !safe_outer_range(function, outer) {
        return false;
    }
    apply_skew(function, outer, inner)
}

fn only_outer_index(expr: &Affine) -> bool {
    expr.terms()
        .all(|(symbol, _)| matches!(symbol, Symbol::Index(0)))
}

fn safe_outer_range(function: &MirFunction, outer: &Level) -> bool {
    let Some(start) = outer.start_affine.as_constant() else {
        return false;
    };
    if start < i128::from(i64::MIN / 4) || start > i128::from(i64::MAX / 4) {
        return false;
    }
    let ranges = crate::opt_range::position_ranges(function);
    let Some(row) = ranges.get(outer.header).and_then(|rows| rows.first()) else {
        return false;
    };
    let Some(range) = row.get(outer.end.index()) else {
        return false;
    };
    range.lo >= i64::MIN / 4 && range.hi <= i64::MAX / 4
}

fn apply_skew(function: &mut MirFunction, outer: &Level, inner: &Level) -> bool {
    let Some(preheader) = function.blocks.get(inner.preheader) else {
        return false;
    };
    let Some(start_position) = preheader.instrs.get(inner.start_position) else {
        return false;
    };
    if !matches!(start_position, MirInstr::Const { dest, .. } if *dest == inner.index) {
        return false;
    }
    let body_block = inner.body;
    let prebody = add_block(function, Vec::new());
    let skewed = crate::opt_polyhedral_emit::fresh_i64(function);
    let new_end = skew_preheader(function, inner, outer, skewed);
    rewrite_header(function, inner, skewed, new_end);
    rewrite_latch(function, inner, skewed);
    if let Some(block) = function.blocks.get_mut(prebody) {
        block.instrs.push(MirInstr::Binary {
            dest: inner.index,
            op: BinaryOp::Subtract,
            left: skewed,
            right: outer.index,
        });
        block.terminator = Some(MirTerminator::Goto(MirBlockId::new(body_block)));
    }
    set_then_target(function, inner.header, prebody);
    true
}

fn skew_preheader(
    function: &mut MirFunction,
    inner: &Level,
    outer: &Level,
    skewed: MirVReg,
) -> MirVReg {
    let preheader = inner.preheader;
    let start_value = emit_const(function, preheader, 0);
    let start_skewed = emit_binary(function, preheader, BinaryOp::Add, start_value, outer.index);
    push_copy(function, preheader, skewed, start_skewed);
    emit_binary(function, preheader, BinaryOp::Add, outer.index, outer.index)
}

fn rewrite_header(function: &mut MirFunction, inner: &Level, skewed: MirVReg, new_end: MirVReg) {
    let condition = function
        .blocks
        .get(inner.header)
        .and_then(|block| block.terminator.as_ref())
        .and_then(|terminator| match terminator {
            MirTerminator::Branch { condition, .. } => Some(*condition),
            _ => None,
        });
    let Some(condition) = condition else {
        return;
    };
    if let Some(block) = function.blocks.get_mut(inner.header) {
        for instr in &mut block.instrs {
            if let MirInstr::Binary {
                dest,
                op: BinaryOp::Less,
                left,
                right,
            } = instr
                && *dest == condition
            {
                *left = skewed;
                *right = new_end;
            }
        }
    }
}

fn rewrite_latch(function: &mut MirFunction, inner: &Level, skewed: MirVReg) {
    if let Some(block) = function.blocks.get_mut(inner.latch) {
        for instr in &mut block.instrs {
            if let MirInstr::Binary {
                dest,
                op: BinaryOp::Add,
                left,
                right,
            } = instr
                && *dest == inner.index
                && (*left == inner.index || *right == inner.index)
            {
                *dest = skewed;
                if *left == inner.index {
                    *left = skewed;
                } else {
                    *right = skewed;
                }
            }
        }
    }
}

fn set_then_target(function: &mut MirFunction, header: usize, target: usize) {
    if let Some(block) = function.blocks.get_mut(header)
        && let Some(MirTerminator::Branch { then_block, .. }) = block.terminator.as_mut()
    {
        *then_block = MirBlockId::new(target);
    }
}
