use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator};
use crate::opt_closed_form::Linear;
use crate::opt_stream_fusion_ops::{ValueFacts, collect_uses};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::{HashMap, HashSet};

pub fn analyze_body(
    function: &MirFunction,
    instrs: &[&MirInstr],
    index: MirVReg,
    facts: &ValueFacts,
) -> Option<(i64, MirVReg, bool, Linear)> {
    let (step, accum) = scan_body(instrs, index, facts)?;
    if step != 1 {
        return None;
    }
    let (sum, subtract, expr, accum_position) = accum?;
    if sum == index || !is_i64(function, sum) || expr == sum {
        return None;
    }
    if !accumulator_isolated(instrs, sum, accum_position) {
        return None;
    }
    let value = eval_value(instrs, index, facts, sum, expr, accum_position)?;
    if value.slope == 0 && value.offset == 0 {
        return None;
    }
    if value.slope < i128::from(i64::MIN)
        || value.slope > i128::from(i64::MAX)
        || value.offset < i128::from(i64::MIN)
        || value.offset > i128::from(i64::MAX)
    {
        return None;
    }
    Some((step, sum, subtract, value))
}

type Accum = Option<(MirVReg, bool, MirVReg, usize)>;

fn scan_body(instrs: &[&MirInstr], index: MirVReg, facts: &ValueFacts) -> Option<(i64, Accum)> {
    let mut step = None;
    let mut accum: Accum = None;
    for (position, instr) in instrs.iter().enumerate() {
        let dest = crate::opt::defined_vreg(instr);
        if dest == Some(index) {
            let MirInstr::Binary {
                op: BinaryOp::Add,
                left,
                right,
                ..
            } = instr
            else {
                return None;
            };
            if step.is_some() {
                return None;
            }
            let delta = if *left == index {
                facts.constant(*right)?
            } else if *right == index {
                facts.constant(*left)?
            } else {
                return None;
            };
            let signed = i64::try_from(delta).ok()?;
            if signed == 0 {
                return None;
            }
            step = Some(signed);
            continue;
        }
        if step.is_some() && uses_reg(instr, index) {
            return None;
        }
        let MirInstr::Binary {
            dest: target,
            op,
            left,
            right,
        } = instr
        else {
            continue;
        };
        if *target != index && matches!(op, BinaryOp::Add | BinaryOp::Subtract) {
            let expr = if *left == *target && *right != *target {
                Some(*right)
            } else if *op == BinaryOp::Add && *right == *target && *left != *target {
                Some(*left)
            } else {
                None
            };
            if let Some(expr) = expr {
                if accum.is_some() {
                    return None;
                }
                accum = Some((*target, *op == BinaryOp::Subtract, expr, position));
            }
        }
    }
    Some((step?, accum))
}

fn accumulator_isolated(instrs: &[&MirInstr], sum: MirVReg, accum_position: usize) -> bool {
    instrs.iter().enumerate().all(|(position, instr)| {
        position == accum_position
            || (crate::opt::defined_vreg(instr) != Some(sum) && !uses_reg(instr, sum))
    })
}

fn eval_value(
    instrs: &[&MirInstr],
    index: MirVReg,
    facts: &ValueFacts,
    sum: MirVReg,
    expr: MirVReg,
    accum_position: usize,
) -> Option<Linear> {
    let mut partial = HashMap::new();
    let mut value = (expr == index).then_some(Linear {
        slope: 1,
        offset: 0,
    });
    for (position, instr) in instrs.iter().enumerate() {
        if position > accum_position {
            break;
        }
        let Some(dest) = crate::opt::defined_vreg(instr) else {
            continue;
        };
        if dest == index || dest == sum {
            continue;
        }
        let poly = eval_instr(instr, index, facts, &partial)?;
        if dest == expr {
            value = Some(poly);
        }
        partial.insert(dest, poly);
    }
    value
}

fn uses_reg(instr: &MirInstr, reg: MirVReg) -> bool {
    let mut uses = HashSet::new();
    collect_uses(instr, &mut uses);
    uses.contains(&reg)
}

fn eval_instr(
    instr: &MirInstr,
    index: MirVReg,
    facts: &ValueFacts,
    partial: &HashMap<MirVReg, Linear>,
) -> Option<Linear> {
    match instr {
        MirInstr::Const {
            value: MirConst::Int(bits),
            ..
        } => Some(Linear {
            slope: 0,
            offset: i128::from(bits.cast_signed()),
        }),
        MirInstr::Copy { source, .. } => eval_operand(*source, index, facts, partial),
        MirInstr::Binary {
            op, left, right, ..
        } => {
            let lhs = eval_operand(*left, index, facts, partial)?;
            let rhs = eval_operand(*right, index, facts, partial)?;
            binary_poly(*op, lhs, rhs)
        }
        _ => None,
    }
}

fn eval_operand(
    reg: MirVReg,
    index: MirVReg,
    facts: &ValueFacts,
    partial: &HashMap<MirVReg, Linear>,
) -> Option<Linear> {
    if reg == index {
        return Some(Linear {
            slope: 1,
            offset: 0,
        });
    }
    if let Some(value) = partial.get(&reg) {
        return Some(*value);
    }
    let constant = i64::try_from(facts.constant(reg)?).ok()?;
    Some(Linear {
        slope: 0,
        offset: i128::from(constant),
    })
}

fn binary_poly(op: BinaryOp, lhs: Linear, rhs: Linear) -> Option<Linear> {
    match op {
        BinaryOp::Add => Some(Linear {
            slope: lhs.slope + rhs.slope,
            offset: lhs.offset + rhs.offset,
        }),
        BinaryOp::Subtract => Some(Linear {
            slope: lhs.slope - rhs.slope,
            offset: lhs.offset - rhs.offset,
        }),
        BinaryOp::Multiply if lhs.slope == 0 => Some(Linear {
            slope: rhs.slope * lhs.offset,
            offset: rhs.offset * lhs.offset,
        }),
        BinaryOp::Multiply if rhs.slope == 0 => Some(Linear {
            slope: lhs.slope * rhs.offset,
            offset: lhs.offset * rhs.offset,
        }),
        _ => None,
    }
}

pub fn guard_live_out(
    function: &MirFunction,
    loop_blocks: &[usize],
    index: MirVReg,
    sum: MirVReg,
    exit: usize,
) -> Option<()> {
    let mut defs = HashSet::new();
    for &body in loop_blocks {
        for instr in &function.blocks.get(body)?.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr) {
                defs.insert(dest);
            }
        }
    }
    defs.remove(&index);
    defs.remove(&sum);
    if defs.is_empty() {
        return Some(());
    }
    for (block_index, block) in function.blocks.iter().enumerate() {
        if loop_blocks.contains(&block_index) {
            continue;
        }
        let mut uses = HashSet::new();
        for instr in &block.instrs {
            collect_uses(instr, &mut uses);
        }
        match block.terminator.as_ref() {
            Some(MirTerminator::Branch { condition, .. }) => {
                uses.insert(*condition);
            }
            Some(MirTerminator::Return(Some(value))) => {
                uses.insert(*value);
            }
            _ => {}
        }
        if !uses.is_disjoint(&defs) {
            return None;
        }
    }
    if exit >= function.blocks.len() {
        return None;
    }
    Some(())
}

pub fn is_i64(function: &MirFunction, reg: MirVReg) -> bool {
    matches!(
        function.vregs.get(reg.index()).map(|info| &info.ty),
        Some(Ty::Int(IntKind::I64))
    )
}
