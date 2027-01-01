use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator};
use crate::opt_cfg::remove_unreachable;
use crate::opt_select_apply::{alloc_vreg, apply_diamond, rename_branch};
use crate::opt_select_scan::{
    predecessor_counts, single_def_consts, speculatable, written_dest,
};
use crate::opt_select_view::find_diamond_spec;
use crate::opt_telemetry::{record_applied, record_run, record_skip};
use bpc_typecheck::Ty;
use std::collections::HashMap;

const MAX_SPECULATE_ROUNDS: usize = 64;

struct ReturnDiamond {
    head: usize,
    condition: MirVReg,
    then_instrs: Vec<MirInstr>,
    else_instrs: Vec<MirInstr>,
    then_value: Option<MirVReg>,
    else_value: Option<MirVReg>,
}

const MAX_ARM_BLOCKS: usize = 8;

fn return_arm(
    function: &MirFunction,
    start: usize,
    head: usize,
    consts: &HashMap<MirVReg, u64>,
    preds: &[usize],
) -> Option<(Vec<MirInstr>, Option<MirVReg>)> {
    let mut instrs = Vec::new();
    let mut local = consts.clone();
    let mut current = start;
    for _ in 0..MAX_ARM_BLOCKS {
        if current == head || preds.get(current).copied().unwrap_or(0) != 1 {
            return None;
        }
        let block = function.blocks.get(current)?;
        for instr in &block.instrs {
            if !speculatable(instr, &local) {
                return None;
            }
            if let Some(dest) = written_dest(instr) {
                local.remove(&dest);
                if let MirInstr::Const {
                    value: MirConst::Int(value),
                    ..
                } = instr
                {
                    local.insert(dest, *value);
                }
            }
            instrs.push(instr.clone());
        }
        match block.terminator.clone()? {
            MirTerminator::Return(value) => return Some((instrs, value)),
            MirTerminator::Goto(next) => current = next.index(),
            _ => return None,
        }
    }
    None
}

fn find_return_diamond(function: &MirFunction) -> Option<ReturnDiamond> {
    let preds = predecessor_counts(function);
    let consts = single_def_consts(function);
    for (head, block) in function.blocks.iter().enumerate() {
        let Some(MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        }) = block.terminator.clone()
        else {
            continue;
        };
        let then_index = then_block.index();
        let else_index = else_block.index();
        if then_index == else_index
            || then_index == head
            || else_index == head
            || then_index >= function.blocks.len()
            || else_index >= function.blocks.len()
        {
            continue;
        }
        let Some((then_instrs, then_value)) =
            return_arm(function, then_index, head, &consts, &preds)
        else {
            continue;
        };
        let Some((else_instrs, else_value)) =
            return_arm(function, else_index, head, &consts, &preds)
        else {
            continue;
        };
        if then_value.is_some() != else_value.is_some() {
            continue;
        }
        return Some(ReturnDiamond {
            head,
            condition,
            then_instrs,
            else_instrs,
            then_value,
            else_value,
        });
    }
    None
}

fn apply_return_diamond(function: &mut MirFunction, plan: ReturnDiamond) -> bool {
    let mut then_map = HashMap::new();
    let then_instrs = rename_branch(function, plan.then_instrs, &mut then_map);
    let mut else_map = HashMap::new();
    let else_instrs = rename_branch(function, plan.else_instrs, &mut else_map);
    let then_value = plan
        .then_value
        .map(|reg| then_map.get(&reg).copied().unwrap_or(reg));
    let else_value = plan
        .else_value
        .map(|reg| else_map.get(&reg).copied().unwrap_or(reg));
    let returned = match (then_value, else_value) {
        (Some(then_reg), Some(else_reg)) => {
            let ty = function
                .vregs
                .get(then_reg.index())
                .map_or(Ty::Bool, |info| info.ty.clone());
            let dest = alloc_vreg(function, ty);
            Some((dest, then_reg, else_reg))
        }
        _ => None,
    };
    let Some(head) = function.blocks.get_mut(plan.head) else {
        return false;
    };
    head.instrs.extend(then_instrs);
    head.instrs.extend(else_instrs);
    match returned {
        Some((dest, then_reg, else_reg)) => {
            head.instrs.push(MirInstr::Select {
                dest,
                condition: plan.condition,
                then_value: then_reg,
                else_value: else_reg,
            });
            head.terminator = Some(MirTerminator::Return(Some(dest)));
        }
        None => {
            head.terminator = Some(MirTerminator::Return(None));
        }
    }
    true
}

pub fn speculate_branches(function: &mut MirFunction) -> usize {
    record_run("speculate_branches");
    let mut converted = 0_usize;
    for _ in 0..MAX_SPECULATE_ROUNDS {
        remove_unreachable(function);
        if let Some(plan) = find_diamond_spec(function) {
            if !crate::opt_scope::block_speculate(plan.head) {
                break;
            }
            apply_diamond(function, plan);
            converted += 1;
            continue;
        }
        if let Some(plan) = find_return_diamond(function) {
            if !crate::opt_scope::block_speculate(plan.head) {
                break;
            }
            if apply_return_diamond(function, plan) {
                converted += 1;
                continue;
            }
        }
        break;
    }
    remove_unreachable(function);
    if converted > 0 {
        record_applied("speculate_branches", converted as u64);
    } else {
        record_skip("speculate_branches", "no_diamond");
    }
    converted
}
