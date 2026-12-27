use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_loop::find_loops;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;

struct Candidate {
    dest: MirVReg,
    root: bool,
    operands: Vec<MirVReg>,
}

pub fn hoist_invariants(function: &mut MirFunction) {
    let mut loops = find_loops(function);
    loops.sort_by_key(|item| item.nodes.len());
    let allowed = single_definition_dests(function);
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    for item in loops {
        let Some(preheader) = item.preheader else {
            continue;
        };
        hoist_loop(function, &item.nodes, preheader, &allowed, &types);
    }
}

fn single_definition_dests(function: &MirFunction) -> Vec<bool> {
    let count = function.vregs.len();
    let mut definitions = vec![0_u32; count];
    let mut bump = |reg: MirVReg| {
        if let Some(slot) = definitions.get_mut(reg.index()) {
            *slot = slot.saturating_add(1);
        }
    };
    for reg in function.params.iter().copied().chain(function.sret) {
        bump(reg);
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = destination(instr) {
                bump(dest);
            }
        }
    }
    definitions
        .into_iter()
        .map(|definitions| definitions == 1)
        .collect()
}

fn hoist_loop(
    function: &mut MirFunction,
    nodes: &[usize],
    preheader: usize,
    allowed: &[bool],
    types: &[Ty],
) {
    let mut defined_in_loop = vec![false; function.vregs.len()];
    for node in nodes {
        if let Some(block) = function.blocks.get(*node) {
            for instr in &block.instrs {
                if let Some(dest) = destination(instr)
                    && let Some(slot) = defined_in_loop.get_mut(dest.index())
                {
                    *slot = true;
                }
            }
        }
    }
    let candidates = collect_candidates(function, nodes, &mut defined_in_loop, allowed, types);
    let selected = select_candidates(&candidates, function.vregs.len());
    let mut hoisted = Vec::new();
    for node in nodes {
        let Some(block) = function.blocks.get_mut(*node) else {
            continue;
        };
        let mut kept = Vec::with_capacity(block.instrs.len());
        for instr in block.instrs.drain(..) {
            let is_selected = destination(&instr)
                .and_then(|dest| selected.get(dest.index()).copied())
                .unwrap_or(false);
            if is_selected {
                hoisted.push(instr);
            } else {
                kept.push(instr);
            }
        }
        block.instrs = kept;
    }
    let mut order = vec![usize::MAX; function.vregs.len()];
    for (index, candidate) in candidates.iter().enumerate() {
        if let Some(slot) = order.get_mut(candidate.dest.index()) {
            *slot = index;
        }
    }
    hoisted.sort_by_key(|instr| {
        destination(instr)
            .and_then(|dest| order.get(dest.index()).copied())
            .unwrap_or(usize::MAX)
    });
    if let Some(block) = function.blocks.get_mut(preheader) {
        block.instrs.append(&mut hoisted);
    }
}

fn collect_candidates(
    function: &MirFunction,
    nodes: &[usize],
    defined_in_loop: &mut [bool],
    allowed: &[bool],
    types: &[Ty],
) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    let mut candidate_dest = vec![false; function.vregs.len()];
    loop {
        let mut changed = false;
        for node in nodes {
            let Some(block) = function.blocks.get(*node) else {
                continue;
            };
            for instr in &block.instrs {
                let Some(dest) = destination(instr) else {
                    continue;
                };
                if candidate_dest.get(dest.index()).copied() == Some(true) {
                    continue;
                }
                if !can_hoist(instr, defined_in_loop, allowed, types) {
                    continue;
                }
                if let Some(slot) = candidate_dest.get_mut(dest.index()) {
                    *slot = true;
                }
                if let Some(slot) = defined_in_loop.get_mut(dest.index()) {
                    *slot = false;
                }
                candidates.push(Candidate {
                    dest,
                    root: is_root(instr),
                    operands: operands(instr),
                });
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    candidates
}

fn select_candidates(candidates: &[Candidate], vreg_count: usize) -> Vec<bool> {
    let mut by_dest = vec![None; vreg_count];
    for (index, candidate) in candidates.iter().enumerate() {
        if let Some(slot) = by_dest.get_mut(candidate.dest.index()) {
            *slot = Some(index);
        }
    }
    let mut selected = vec![false; vreg_count];
    let mut stack: Vec<MirVReg> = candidates
        .iter()
        .filter(|candidate| candidate.root)
        .map(|candidate| candidate.dest)
        .collect();
    while let Some(reg) = stack.pop() {
        let Some(slot) = selected.get_mut(reg.index()) else {
            continue;
        };
        if *slot {
            continue;
        }
        *slot = true;
        let Some(index) = by_dest.get(reg.index()).copied().flatten() else {
            continue;
        };
        let Some(candidate) = candidates.get(index) else {
            continue;
        };
        for operand in &candidate.operands {
            if by_dest.get(operand.index()).copied().flatten().is_some()
                && selected.get(operand.index()).copied() == Some(false)
            {
                stack.push(*operand);
            }
        }
    }
    selected
}
fn is_root(instr: &MirInstr) -> bool {
    matches!(
        instr,
        MirInstr::Binary { .. }
            | MirInstr::Unary { .. }
            | MirInstr::Cast { .. }
            | MirInstr::Offset { .. }
            | MirInstr::Index { .. }
    )
}
fn operands(instr: &MirInstr) -> Vec<MirVReg> {
    match instr {
        MirInstr::Copy { source, .. } => vec![*source],
        MirInstr::Binary { left, right, .. } => vec![*left, *right],
        MirInstr::Unary { operand, .. } | MirInstr::Cast { operand, .. } => vec![*operand],
        MirInstr::Offset { base, .. } => vec![*base],
        MirInstr::Index { base, index, .. } => vec![*base, *index],
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => vec![*condition, *then_value, *else_value],
        _ => Vec::new(),
    }
}
fn can_hoist(instr: &MirInstr, defined_in_loop: &[bool], allowed: &[bool], types: &[Ty]) -> bool {
    let Some(dest) = destination(instr) else {
        return false;
    };
    if allowed.get(dest.index()).copied() != Some(true) {
        return false;
    }
    match instr {
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. } => true,
        MirInstr::Copy { source, .. } => invariant(*source, defined_in_loop),
        MirInstr::Binary {
            op, left, right, ..
        } => {
            !matches!(op, BinaryOp::Divide | BinaryOp::Remainder)
                && invariant(*left, defined_in_loop)
                && invariant(*right, defined_in_loop)
        }
        MirInstr::Unary { op, operand, .. } => {
            matches!(op, UnaryOp::Negate | UnaryOp::Not | UnaryOp::BitNot)
                && invariant(*operand, defined_in_loop)
        }
        MirInstr::Cast {
            operand, target, ..
        } => {
            let source_float = types
                .get(operand.index())
                .is_some_and(|ty| matches!(ty, Ty::F32 | Ty::F64));
            let target_float = matches!(target, Ty::F32 | Ty::F64);
            !source_float && !target_float && invariant(*operand, defined_in_loop)
        }
        MirInstr::Offset { base, .. } => invariant(*base, defined_in_loop),
        MirInstr::Index { base, index, .. } => {
            invariant(*base, defined_in_loop) && invariant(*index, defined_in_loop)
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            invariant(*condition, defined_in_loop)
                && invariant(*then_value, defined_in_loop)
                && invariant(*else_value, defined_in_loop)
        }
        _ => false,
    }
}

fn invariant(reg: MirVReg, defined_in_loop: &[bool]) -> bool {
    defined_in_loop.get(reg.index()).copied() == Some(false)
}

fn destination(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::MulHigh { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Load { dest, .. }
        | MirInstr::LoadBe { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::VectorCompare { dest, .. }
        | MirInstr::ScanEq { dest, .. }
        | MirInstr::Select { dest, .. } => Some(*dest),
        MirInstr::Call { dest, .. } => *dest,
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::VectorBinary { .. }
        | MirInstr::VectorSimd { .. }
        | MirInstr::VectorUnary { .. }
        | MirInstr::ShuffleLut { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => None,
    }
}
