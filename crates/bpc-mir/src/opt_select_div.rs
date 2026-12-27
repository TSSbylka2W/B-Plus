use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use crate::opt_stream_fusion_ops::{ValueFacts, collect_uses};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
enum Rewrite {
    Shift(u64),
    Zero,
}

pub fn specialize_select_divisions(function: &mut MirFunction) {
    let facts = ValueFacts::build(function);
    let uses = count_uses(function);
    let mut rewrites: Vec<(usize, usize, Rewrite)> = Vec::new();
    for (block_index, block) in function.blocks.iter().enumerate() {
        collect_block_rewrites(block_index, block, &facts, &uses, &mut rewrites);
    }
    rewrites.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| right.1.cmp(&left.1)));
    for (block_index, position, rewrite) in rewrites {
        apply_rewrite(function, block_index, position, rewrite);
    }
}

fn collect_block_rewrites(
    block_index: usize,
    block: &crate::ir::MirBlock,
    facts: &ValueFacts,
    uses: &[u32],
    rewrites: &mut Vec<(usize, usize, Rewrite)>,
) {
    let mut definitions: HashMap<MirVReg, (usize, &MirInstr)> = HashMap::new();
    for (position, instr) in block.instrs.iter().enumerate() {
        if let Some(dest) = crate::opt::defined_vreg(instr) {
            definitions.insert(dest, (position, instr));
        }
    }
    for (position, instr) in block.instrs.iter().enumerate() {
        let MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } = instr
        else {
            continue;
        };
        if let Some(rewrite) = match_rewrite(
            position,
            *condition,
            *then_value,
            *else_value,
            &definitions,
            facts,
            uses,
        ) {
            rewrites.push((block_index, rewrite.0, rewrite.1));
        }
    }
}

fn resolve_def<'a>(
    reg: MirVReg,
    limit: usize,
    definitions: &HashMap<MirVReg, (usize, &'a MirInstr)>,
) -> Option<(MirVReg, usize, &'a MirInstr)> {
    let mut current = reg;
    for _ in 0..16 {
        let (position, instr) = definitions.get(&current).copied()?;
        if position >= limit {
            return None;
        }
        match instr {
            MirInstr::Copy { source, .. } => current = *source,
            _ => return Some((current, position, instr)),
        }
    }
    None
}

fn match_rewrite(
    select_position: usize,
    condition: MirVReg,
    then_value: MirVReg,
    else_value: MirVReg,
    definitions: &HashMap<MirVReg, (usize, &MirInstr)>,
    facts: &ValueFacts,
    uses: &[u32],
) -> Option<(usize, Rewrite)> {
    let (_, condition_position, condition_instr) =
        resolve_def(condition, select_position, definitions)?;
    let (compared, fact_on_then) = zero_compare(condition_instr, facts)?;
    let (_, _, remainder_instr) = resolve_def(compared, condition_position, definitions)?;
    let (dividend, divisor) = divisibility(remainder_instr, facts)?;
    let target = if fact_on_then { then_value } else { else_value };
    let (
        target_dest,
        target_position,
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        },
    ) = resolve_def(target, select_position, definitions)?
    else {
        return None;
    };
    if target_position >= select_position || *dest != target_dest {
        return None;
    }
    if facts.key(*left) != facts.key(dividend) {
        return None;
    }
    if uses.get(dest.index()).copied().unwrap_or(0) != 1 {
        return None;
    }
    let arm_divisor = facts.constant(*right)?;
    if arm_divisor < 2 || !arm_divisor.is_power_of_two() || divisor % arm_divisor != 0 {
        return None;
    }
    let rewrite = match op {
        BinaryOp::Divide => Rewrite::Shift(u64::from(arm_divisor.trailing_zeros())),
        BinaryOp::Remainder => Rewrite::Zero,
        _ => return None,
    };
    Some((target_position, rewrite))
}

fn apply_rewrite(
    function: &mut MirFunction,
    block_index: usize,
    position: usize,
    rewrite: Rewrite,
) {
    let Some(block) = function.blocks.get_mut(block_index) else {
        return;
    };
    let Some(MirInstr::Binary { dest, left, .. }) = block.instrs.get(position) else {
        return;
    };
    let dest = *dest;
    let left = *left;
    match rewrite {
        Rewrite::Shift(shift) => {
            let reg = MirVReg::new(function.vregs.len());
            function.vregs.push(MirVRegInfo {
                ty: Ty::Int(IntKind::I64),
                unique: false,
                disjoint: false,
            });
            let constant = MirInstr::Const {
                dest: reg,
                value: MirConst::Int(shift),
            };
            let shifted = MirInstr::Binary {
                dest,
                op: BinaryOp::ShiftRight,
                left,
                right: reg,
            };
            block.instrs[position] = shifted;
            block.instrs.insert(position, constant);
        }
        Rewrite::Zero => {
            block.instrs[position] = MirInstr::Const {
                dest,
                value: MirConst::Int(0),
            };
        }
    }
}

fn zero_compare(instr: &MirInstr, facts: &ValueFacts) -> Option<(MirVReg, bool)> {
    let MirInstr::Binary {
        op, left, right, ..
    } = instr
    else {
        return None;
    };
    let equality = match op {
        BinaryOp::Equal => true,
        BinaryOp::NotEqual => false,
        _ => return None,
    };
    if facts.constant(*right) == Some(0) {
        return Some((*left, equality));
    }
    if facts.constant(*left) == Some(0) {
        return Some((*right, equality));
    }
    None
}

fn divisibility(instr: &MirInstr, facts: &ValueFacts) -> Option<(MirVReg, u64)> {
    let MirInstr::Binary {
        op, left, right, ..
    } = instr
    else {
        return None;
    };
    match op {
        BinaryOp::Remainder => {
            let divisor = facts.constant(*right)?;
            (divisor >= 2 && divisor.is_power_of_two()).then_some((*left, divisor))
        }
        BinaryOp::BitAnd => {
            let mask = facts.constant(*right)?;
            let divisor = mask.checked_add(1)?;
            (divisor >= 2 && divisor.is_power_of_two()).then_some((*left, divisor))
        }
        _ => None,
    }
}

fn count_uses(function: &MirFunction) -> Vec<u32> {
    let mut counts = vec![0u32; function.vregs.len()];
    let mut seen = HashSet::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            seen.clear();
            collect_uses(instr, &mut seen);
            for reg in seen.drain() {
                if let Some(slot) = counts.get_mut(reg.index()) {
                    *slot = slot.saturating_add(1);
                }
            }
        }
        if let Some(MirTerminator::Branch { condition, .. }) = &block.terminator
            && let Some(slot) = counts.get_mut(condition.index())
        {
            *slot = slot.saturating_add(1);
        }
    }
    counts
}
