use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator};
use crate::opt_select_scan::{
    collect_outside_mentions, predecessor_counts, single_def_consts, speculatable, written_dest,
};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::{HashMap, HashSet};

pub struct Diamond {
    pub head: usize,
    pub merge: usize,
    pub condition: MirVReg,
    pub destinations: Vec<MirVReg>,
    pub then_instrs: Vec<MirInstr>,
    pub else_instrs: Vec<MirInstr>,
    pub snap_condition: bool,
}
const MAX_IF_CONV_INSTRS: usize = 6;
const MAX_IF_CONV_IMBALANCE: usize = 6;

pub struct BranchView {
    instrs: Vec<MirInstr>,
    target: MirBlockId,
    written: HashSet<MirVReg>,
    blocks: Vec<usize>,
}

fn branch_cost(instrs: &[MirInstr]) -> usize {
    let select_conditions: HashSet<MirVReg> = instrs
        .iter()
        .filter_map(|instr| match instr {
            MirInstr::Select { condition, .. } => Some(*condition),
            _ => None,
        })
        .collect();
    instrs
        .iter()
        .filter(|instr| {
            let cheap = match instr {
                MirInstr::Select { .. } => true,
                MirInstr::Binary { dest, .. } => select_conditions.contains(dest),
                _ => false,
            };
            !cheap
                && !matches!(
                    instr,
                    MirInstr::Copy { .. } | MirInstr::Const { .. } | MirInstr::Cast { .. }
                )
        })
        .count()
}

fn is_byte_type(function: &MirFunction, reg: MirVReg) -> bool {
    matches!(
        function.vregs.get(reg.index()).map(|info| &info.ty),
        Some(Ty::Int(IntKind::I8 | IntKind::U8))
    )
}

fn compares_byte_with_const(
    function: &MirFunction,
    instrs: &[MirInstr],
    consts: &mut HashSet<MirVReg>,
) -> bool {
    for instr in instrs {
        if let MirInstr::Const { dest, .. } = instr {
            consts.insert(*dest);
        }
    }
    instrs.iter().any(|instr| {
        let MirInstr::Binary {
            op, left, right, ..
        } = instr
        else {
            return false;
        };
        if !matches!(
            op,
            BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
        ) {
            return false;
        }
        (is_byte_type(function, *left) && consts.contains(right))
            || (is_byte_type(function, *right) && consts.contains(left))
    })
}

pub fn find_diamond(function: &MirFunction) -> Option<Diamond> {
    find_diamond_limited(function, MAX_IF_CONV_INSTRS, MAX_IF_CONV_IMBALANCE, None)
}

pub fn find_diamond_limited(
    function: &MirFunction,
    max_instrs: usize,
    max_imbalance: usize,
    allowed: Option<&HashSet<usize>>,
) -> Option<Diamond> {
    find_diamond_mode(function, max_instrs, max_imbalance, allowed, false)
}

pub const SPEC_MAX_INSTRS: usize = 28;
pub const SPEC_MAX_IMBALANCE: usize = 24;

pub fn find_diamond_spec(function: &MirFunction) -> Option<Diamond> {
    find_diamond_mode(
        function,
        SPEC_MAX_INSTRS,
        SPEC_MAX_IMBALANCE,
        None,
        true,
    )
}

fn find_diamond_mode(
    function: &MirFunction,
    max_instrs: usize,
    max_imbalance: usize,
    allowed: Option<&HashSet<usize>>,
    allow_byte_cmp: bool,
) -> Option<Diamond> {
    let predicates = predecessor_counts(function);
    let static_consts = single_def_consts(function);
    let entry = function.entry.index();
    for (head, block) in function.blocks.iter().enumerate() {
        if allowed.is_some_and(|set| !set.contains(&head)) {
            continue;
        }
        let Some(MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        }) = block.terminator.as_ref()
        else {
            continue;
        };
        let then_index = then_block.index();
        let else_index = else_block.index();
        if then_index == else_index
            || then_index == head
            || else_index == head
            || then_index == entry
            || else_index == entry
            || block
                .instrs
                .iter()
                .any(|instr| matches!(instr, MirInstr::Call { .. }))
        {
            continue;
        }
        let then_preds = predicates.get(then_index).copied().unwrap_or(0);
        let else_preds = predicates.get(else_index).copied().unwrap_or(0);
        if then_preds != 1 || else_preds == 0 {
            continue;
        }
        let forbidden = [head, entry, then_index, else_index];
        let Some(then_view) = branch_view(
            function,
            then_index,
            &static_consts,
            &predicates,
            &forbidden,
        ) else {
            continue;
        };
        let else_view = if else_preds == 1 {
            branch_view(
                function,
                else_index,
                &static_consts,
                &predicates,
                &forbidden,
            )
        } else {
            shared_else_branch(function, else_index, then_view.target)
        };
        let Some(else_view) = else_view else {
            continue;
        };
        if then_view.target != else_view.target {
            continue;
        }
        let mut const_regs: HashSet<MirVReg> = static_consts.keys().copied().collect();
        if !allow_byte_cmp
            && (compares_byte_with_const(function, &block.instrs, &mut const_regs)
                || compares_byte_with_const(function, &then_view.instrs, &mut const_regs)
                || compares_byte_with_const(function, &else_view.instrs, &mut const_regs))
        {
            continue;
        }
        let then_cost = branch_cost(&then_view.instrs);
        let else_cost = branch_cost(&else_view.instrs);
        if then_cost > max_instrs
            || else_cost > max_instrs
            || then_cost.abs_diff(else_cost) > max_imbalance
        {
            continue;
        }
        let merge = then_view.target.index();
        if merge >= function.blocks.len()
            || then_view.blocks.contains(&merge)
            || else_view.blocks.contains(&merge)
        {
            continue;
        }
        let Some(destinations) = select_destinations(function, &forbidden, &then_view, &else_view)
        else {
            continue;
        };
        let snap_condition = destinations.contains(condition);
        return Some(Diamond {
            head,
            merge,
            condition: *condition,
            destinations,
            then_instrs: then_view.instrs,
            else_instrs: else_view.instrs,
            snap_condition,
        });
    }
    None
}

fn select_destinations(
    function: &MirFunction,
    forbidden: &[usize],
    then_view: &BranchView,
    else_view: &BranchView,
) -> Option<Vec<MirVReg>> {
    let written: HashSet<MirVReg> = then_view
        .written
        .union(&else_view.written)
        .copied()
        .collect();
    if written.is_empty() {
        return None;
    }
    let mentioned =
        collect_outside_mentions(function, forbidden, &then_view.blocks, &else_view.blocks);
    let mut destinations: Vec<MirVReg> = written.intersection(&mentioned).copied().collect();
    if destinations.is_empty() {
        return None;
    }
    destinations.sort_by_key(|reg| reg.index());
    Some(destinations)
}

fn shared_else_branch(
    function: &MirFunction,
    start: usize,
    target: MirBlockId,
) -> Option<BranchView> {
    let block = function.blocks.get(start)?;
    let Some(MirTerminator::Goto(next)) = block.terminator.as_ref() else {
        return None;
    };
    if !block.instrs.is_empty() || *next != target {
        return None;
    }
    Some(BranchView {
        instrs: Vec::new(),
        target,
        written: HashSet::new(),
        blocks: vec![start],
    })
}
mod opt_select_view_ext1;
pub use self::opt_select_view_ext1::*;
