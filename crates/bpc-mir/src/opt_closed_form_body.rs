use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator};
use crate::opt_closed_form::Poly;
use crate::opt_stream_fusion_ops::{ValueFacts, collect_uses};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::{HashMap, HashSet};

pub fn analyze_body(
    function: &MirFunction,
    instrs: &[&MirInstr],
    index: MirVReg,
    facts: &ValueFacts,
) -> Option<(i64, MirVReg, bool, Poly)> {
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
    if value.constant == 0 && value.linear == 0 && value.quadratic == 0 {
        return None;
    }
    if !fits_i64(value.constant) || !fits_i64(value.linear) || !fits_i64(value.quadratic) {
        return None;
    }
    Some((step, sum, subtract, value))
}

fn fits_i64(value: i128) -> bool {
    value >= i128::from(i64::MIN) && value <= i128::from(i64::MAX)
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
) -> Option<Poly> {
    let mut partial = HashMap::new();
    let x = Poly {
        constant: 0,
        linear: 1,
        quadratic: 0,
    };
    let mut value = (expr == index).then_some(x);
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
    partial: &HashMap<MirVReg, Poly>,
) -> Option<Poly> {
    match instr {
        MirInstr::Const {
            value: MirConst::Int(bits),
            ..
        } => Some(Poly {
            constant: i128::from(bits.cast_signed()),
            linear: 0,
            quadratic: 0,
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
    partial: &HashMap<MirVReg, Poly>,
) -> Option<Poly> {
    if reg == index {
        return Some(Poly {
            constant: 0,
            linear: 1,
            quadratic: 0,
        });
    }
    if let Some(value) = partial.get(&reg) {
        return Some(*value);
    }
    let constant = i64::try_from(facts.constant(reg)?).ok()?;
    Some(Poly {
        constant: i128::from(constant),
        linear: 0,
        quadratic: 0,
    })
}

fn high_term(lhs: Poly, rhs: Poly) -> bool {
    lhs.quadratic * rhs.linear != 0
        || lhs.linear * rhs.quadratic != 0
        || lhs.quadratic * rhs.quadratic != 0
}

fn multiply_poly(lhs: Poly, rhs: Poly) -> Option<Poly> {
    if high_term(lhs, rhs) {
        return None;
    }
    let constant = lhs.constant * rhs.constant;
    let linear = lhs.constant * rhs.linear + lhs.linear * rhs.constant;
    let quadratic = quadratic_product(lhs, rhs);
    Some(Poly {
        constant,
        linear,
        quadratic,
    })
}

fn quadratic_product(lhs: Poly, rhs: Poly) -> i128 {
    let from_constant = lhs.constant * rhs.quadratic;
    let from_linear = lhs.linear * rhs.linear;
    let from_quadratic = lhs.quadratic * rhs.constant;
    from_constant + from_linear + from_quadratic
}

fn binary_poly(op: BinaryOp, lhs: Poly, rhs: Poly) -> Option<Poly> {
    match op {
        BinaryOp::Add => Some(Poly {
            constant: lhs.constant + rhs.constant,
            linear: lhs.linear + rhs.linear,
            quadratic: lhs.quadratic + rhs.quadratic,
        }),
        BinaryOp::Subtract => Some(Poly {
            constant: lhs.constant - rhs.constant,
            linear: lhs.linear - rhs.linear,
            quadratic: lhs.quadratic - rhs.quadratic,
        }),
        BinaryOp::Multiply => multiply_poly(lhs, rhs),
        BinaryOp::ShiftLeft if rhs.linear == 0 && rhs.quadratic == 0 => {
            let shift = u32::try_from(rhs.constant).ok()?;
            if shift >= 64 {
                return None;
            }
            let factor = 1_i128 << shift;
            multiply_poly(
                lhs,
                Poly {
                    constant: factor,
                    linear: 0,
                    quadratic: 0,
                },
            )
        }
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
