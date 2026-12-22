use crate::ids::MirBlockId;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt::defined_vreg;
use crate::opt_polyhedral_dep::{Domain, Side, System, domain_roots_may_alias};
use crate::opt_polyhedral_env::Access;
use crate::opt_polyhedral_fm::Feasibility;
use crate::opt_polyhedral_nest::{Level, Nest};
use crate::opt_polyhedral_pure::{instrs_defs, instrs_uses, pure_instruction, terminator_uses};

pub fn try_fusion(function: &mut MirFunction, nests: &[Nest]) -> bool {
    for pair in 0..nests.len().saturating_sub(1) {
        let (Some(first), Some(second)) = (nests.get(pair), nests.get(pair + 1)) else {
            continue;
        };
        if !crate::opt_polyhedral_cache::symbolic_or_large(first) {
            continue;
        }
        if let Some((first_level, second_level, extra_setup)) =
            fuse_candidate(function, first, second)
            && apply_fusion(function, first_level, second_level, &extra_setup)
        {
            return true;
        }
    }
    false
}

fn fuse_candidate<'a>(
    function: &MirFunction,
    first: &'a Nest,
    second: &'a Nest,
) -> Option<(&'a Level, &'a Level, Vec<MirInstr>)> {
    if first.levels.len() != 1 || second.levels.len() != 1 {
        return None;
    }
    let first_level = first.levels.first()?;
    let second_level = second.levels.first()?;
    if !same_iteration_space(first_level, second_level) {
        return None;
    }
    if first_level.exit != second_level.preheader {
        return None;
    }
    let extra_setup = extra_setup(function, second_level)?;
    if !setup_defs_local(function, second_level, &extra_setup) {
        return None;
    }
    if !control_defs_private(function, second_level, &extra_setup) {
        return None;
    }
    if !registers_separate(function, first_level, second_level, &extra_setup) {
        return None;
    }
    let domain = crate::opt_polyhedral::build_domain(first, function);
    if !fusion_legal(&domain, &first.accesses, &second.accesses) {
        return None;
    }
    Some((first_level, second_level, extra_setup))
}

pub fn fusion_legal(domain: &Domain, first: &[Access], second: &[Access]) -> bool {
    if domain.levels.is_empty() {
        return false;
    }
    for left in first {
        for right in second {
            if !(left.write || right.write)
                || !domain_roots_may_alias(domain, left.root, right.root)
            {
                continue;
            }
            let mut system = System::new(domain.levels.len(), &domain.invariants, &domain.bounds);
            if system.add_domain(&domain.levels).is_none()
                || system.add_overlap(left, right).is_none()
                || system.add_strict(Side::Second, Side::First, 0).is_none()
            {
                return false;
            }
            if system.classify() != Feasibility::Infeasible {
                return false;
            }
        }
    }
    true
}

fn same_iteration_space(first: &Level, second: &Level) -> bool {
    first.start == second.start
        && first.start_affine == second.start_affine
        && first.end_affine == second.end_affine
        && first.end == second.end
}

fn extra_setup(function: &MirFunction, second: &Level) -> Option<Vec<MirInstr>> {
    let block = function.blocks.get(second.preheader)?;
    let mut extra = Vec::new();
    for (position, instr) in block.instrs.iter().enumerate() {
        if position == second.start_position {
            continue;
        }
        if !pure_instruction(instr) {
            return None;
        }
        extra.push(instr.clone());
    }
    Some(extra)
}

fn setup_defs_local(function: &MirFunction, second: &Level, extra: &[MirInstr]) -> bool {
    let defs = instrs_defs(extra);
    if defs.contains(&second.index) {
        return false;
    }
    for (index, block) in function.blocks.iter().enumerate() {
        if index == second.preheader || index == second.body {
            continue;
        }
        let mut uses = instrs_uses(&block.instrs);
        uses.extend(terminator_uses(block.terminator.as_ref()));
        if uses.iter().any(|reg| defs.contains(reg)) {
            return false;
        }
    }
    true
}

fn control_defs_private(function: &MirFunction, second: &Level, extra: &[MirInstr]) -> bool {
    let mut defs = instrs_defs(
        function
            .blocks
            .get(second.header)
            .map_or(&[][..], |block| block.instrs.as_slice()),
    );
    if let Some(latch) = function.blocks.get(second.latch) {
        defs.extend(instrs_defs(&latch.instrs));
    }
    defs.remove(&second.index);
    if defs.is_empty() {
        return true;
    }
    if instrs_uses(extra).iter().any(|reg| defs.contains(reg)) {
        return false;
    }
    function
        .blocks
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != second.header && *index != second.latch)
        .all(|(_, block)| {
            let mut uses = instrs_uses(&block.instrs);
            uses.extend(terminator_uses(block.terminator.as_ref()));
            !uses.iter().any(|reg| defs.contains(reg))
        })
}

fn registers_separate(
    function: &MirFunction,
    first: &Level,
    second: &Level,
    extra: &[MirInstr],
) -> bool {
    let Some(first_body) = function.blocks.get(first.body) else {
        return false;
    };
    let Some(second_body) = function.blocks.get(second.body) else {
        return false;
    };
    let mut first_uses = instrs_uses(&first_body.instrs);
    let mut first_local_defs = instrs_defs(&first_body.instrs);
    for block_index in [first.header, first.latch] {
        if let Some(block) = function.blocks.get(block_index) {
            first_uses.extend(instrs_uses(&block.instrs));
            first_uses.extend(terminator_uses(block.terminator.as_ref()));
            first_local_defs.extend(instrs_defs(&block.instrs));
        }
    }
    first_local_defs.remove(&first.index);
    let extra_uses = instrs_uses(extra);
    let extra_defs = instrs_defs(extra);
    let second_uses = instrs_uses(&second_body.instrs);
    let second_defs = instrs_defs(&second_body.instrs);
    if extra_uses.contains(&second.index)
        || extra_uses.contains(&first.index)
        || second_uses.contains(&first.index)
    {
        return false;
    }
    if extra_defs.contains(&first.index) || second_defs.contains(&first.index) {
        return false;
    }
    if extra_uses.iter().any(|reg| second_defs.contains(reg)) {
        return false;
    }
    if extra_uses.iter().any(|reg| first_local_defs.contains(reg)) {
        return false;
    }
    if second_uses.iter().any(|reg| first_local_defs.contains(reg)) {
        return false;
    }
    if extra_defs.iter().any(|reg| first_local_defs.contains(reg)) {
        return false;
    }
    if extra_defs.iter().any(|reg| second_defs.contains(reg)) {
        return false;
    }
    if extra_defs.iter().any(|reg| first_uses.contains(reg)) {
        return false;
    }
    if second_defs.iter().any(|reg| first_uses.contains(reg)) {
        return false;
    }
    true
}

fn apply_fusion(
    function: &mut MirFunction,
    first: &Level,
    second: &Level,
    extra_setup: &[MirInstr],
) -> bool {
    let Some(first_body) = function
        .blocks
        .get(first.body)
        .map(|block| block.instrs.clone())
    else {
        return false;
    };
    let Some(second_body) = function
        .blocks
        .get(second.body)
        .map(|block| block.instrs.clone())
    else {
        return false;
    };
    if !goto_to(function, first.body, first.latch) || !goto_to(function, second.body, second.latch)
    {
        return false;
    }
    let mut combined = first_body;
    for instr in extra_setup.iter().chain(second_body.iter()) {
        let mut rewritten = instr.clone();
        crate::opt_stream_fusion_ops::rewrite_operands(&mut rewritten, second.index, first.index);
        if defined_vreg(&rewritten) == Some(second.index) {
            return false;
        }
        combined.push(rewritten);
    }
    let Some(body) = function.blocks.get_mut(first.body) else {
        return false;
    };
    body.instrs = combined;
    body.terminator = Some(MirTerminator::Goto(MirBlockId::new(first.latch)));
    if let Some(header) = function.blocks.get_mut(first.header)
        && let Some(MirTerminator::Branch { else_block, .. }) = header.terminator.as_mut()
    {
        *else_block = MirBlockId::new(second.exit);
    }
    true
}

fn goto_to(function: &MirFunction, block: usize, target: usize) -> bool {
    matches!(
        function.blocks.get(block).and_then(|item| item.terminator.as_ref()),
        Some(MirTerminator::Goto(next)) if next.index() == target
    )
}
