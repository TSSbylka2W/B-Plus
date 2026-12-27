use crate::ptx::flow::{State, integer_bounds, range};
use crate::ptx::flow_bounds::{Step, const_value};
use crate::ptx::ranges::{Range, arithmetic};
use crate::ptx::types::{int_kind, vreg_ty};
use bpc_mir::{MirConst, MirFunction, MirInstr, MirTerminator, MirVReg};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use std::collections::BTreeSet;

fn operand_range(
    function: &MirFunction,
    members: &BTreeSet<usize>,
    entry: &State,
    vreg: MirVReg,
    depth: usize,
) -> Range {
    if depth > 32 {
        return Range::unknown();
    }
    if let Some(value) = entry.get(vreg.index()).and_then(|slot| *slot) {
        return value;
    }
    if let Some(value) = const_value(function, vreg) {
        return Range::exact(i128::from(value));
    }
    for block_index in members {
        let Some(block) = function.blocks.get(*block_index) else {
            continue;
        };
        for instr in &block.instrs {
            match instr {
                MirInstr::Const { dest, value } if *dest == vreg => {
                    if let MirConst::Int(bits) = value {
                        return Range::exact(i128::from(*bits as i64));
                    }
                }
                MirInstr::Copy { dest, source } if *dest == vreg => {
                    return operand_range(function, members, entry, *source, depth + 1);
                }
                MirInstr::Binary {
                    dest,
                    op,
                    left,
                    right,
                } if *dest == vreg => {
                    let left_range = operand_range(function, members, entry, *left, depth + 1);
                    let right_range = operand_range(function, members, entry, *right, depth + 1);
                    if let Some(value) = arithmetic(*op, left_range, right_range, true) {
                        return value;
                    }
                }
                MirInstr::Cast { dest, operand, .. } if *dest == vreg => {
                    return operand_range(function, members, entry, *operand, depth + 1);
                }
                _ => {}
            }
        }
    }
    let ty = vreg_ty(function, vreg);
    int_kind(&ty).map_or(Range::unknown(), integer_bounds)
}

pub(crate) fn loop_bound(
    function: &MirFunction,
    component: &[usize],
    members: &BTreeSet<usize>,
    entry: &State,
    steps: &[Step],
) -> Result<i64, String> {
    let mut best: Option<i128> = None;
    for block_index in component {
        let Some(block) = function.blocks.get(*block_index) else {
            continue;
        };
        let Some(MirTerminator::Branch { condition, .. }) = &block.terminator else {
            continue;
        };
        let Some((_op, left, right, _)) = comparison_of(block, *condition) else {
            continue;
        };
        let left_range = operand_range(function, members, entry, left, 0);
        let right_range = operand_range(function, members, entry, right, 0);
        let left_step = steps.iter().find(|step| step.vreg == left);
        let right_step = steps.iter().find(|step| step.vreg == right);
        let pairs = [
            (left_step, left_range, right_range),
            (right_step, right_range, left_range),
        ];
        for (step, variable, other) in pairs {
            let (Some(step), true) = (step, variable.is_finite() && other.is_finite()) else {
                continue;
            };
            if step.delta == 0 {
                continue;
            }
            let distance = variable
                .lo
                .abs()
                .max(variable.hi.abs())
                .saturating_add(other.lo.abs().max(other.hi.abs()));
            let size = i128::from(step.delta.unsigned_abs().max(1));
            let estimate = (distance / size + 2).max(1).min(1 << 20);
            best = Some(best.map_or(estimate, |current| current.min(estimate)));
        }
    }
    let Some(bound) = best else {
        let block = component.first().copied().unwrap_or(0);
        return Err(format!(
            "unbounded loop at block b{block} (missing static range on loop bound)"
        ));
    };
    i64::try_from(bound).map_err(|_| "loop bound exceeds supported static range".to_owned())
}

pub(crate) fn clamps_for(entry: &State, steps: &[Step], bound: i64) -> Vec<(MirVReg, Range)> {
    let mut clamps = Vec::new();
    for step in steps {
        let initial = range(entry, step.vreg);
        if !initial.is_finite() || step.delta == 0 {
            continue;
        }
        let span = i128::from(bound)
            .saturating_mul(i128::from(step.delta))
            .clamp(-(1 << 40), 1 << 40);
        let range = if step.delta > 0 {
            Range::new(initial.lo, initial.hi.saturating_add(span))
        } else {
            Range::new(initial.lo.saturating_add(span), initial.hi)
        };
        clamps.push((step.vreg, range.clamp()));
    }
    clamps
}

pub(crate) fn apply_clamps(state: &mut State, clamps: &[(MirVReg, Range)]) {
    for (vreg, clamp) in clamps {
        if let Some(current) = state.get_mut(vreg.index()).and_then(Option::as_mut)
            && let Some(intersection) = current.intersect(*clamp)
        {
            *current = intersection;
        }
    }
}

pub(crate) fn comparison_of(
    block: &bpc_mir::MirBlock,
    condition: MirVReg,
) -> Option<(BinaryOp, MirVReg, MirVReg, bool)> {
    let mut invert = false;
    let mut target = condition;
    for _ in 0..4 {
        for instr in block.instrs.iter().rev() {
            match instr {
                MirInstr::Binary {
                    dest,
                    op,
                    left,
                    right,
                } if *dest == target
                    && matches!(
                        op,
                        BinaryOp::Equal
                            | BinaryOp::NotEqual
                            | BinaryOp::Less
                            | BinaryOp::LessEqual
                            | BinaryOp::Greater
                            | BinaryOp::GreaterEqual
                    ) =>
                {
                    return Some((*op, *left, *right, invert));
                }
                MirInstr::Unary {
                    dest,
                    op: UnaryOp::Not,
                    operand,
                } if *dest == target => {
                    target = *operand;
                    invert = !invert;
                }
                MirInstr::Copy { dest, source } if *dest == target => {
                    target = *source;
                }
                _ => {}
            }
        }
    }
    None
}
