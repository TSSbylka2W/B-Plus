use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_memory_pack_addr::{AddrInfo, BaseRef};
use crate::opt_memory_pack_live::{Liveness, compute};
use crate::opt_memory_pack_slots::{Effect, analyze_effects, analyze_safety};

fn same_address(info: &AddrInfo, first: MirVReg, second: MirVReg) -> bool {
    if first == second {
        return true;
    }
    let left = info.resolve(first);
    let right = info.resolve(second);
    left.base != BaseRef::Unknown
        && left.base == right.base
        && left.offset.is_some()
        && left.offset == right.offset
}

fn elide_self_copies(function: &mut MirFunction, info: &AddrInfo) -> bool {
    let mut changed = false;
    for block in &mut function.blocks {
        let original = std::mem::take(&mut block.instrs);
        let mut kept = Vec::with_capacity(original.len());
        for instr in original {
            if let MirInstr::MemCopy { dest, source, .. } = &instr
                && same_address(info, *dest, *source)
            {
                changed = true;
                continue;
            }
            kept.push(instr);
        }
        block.instrs = kept;
    }
    changed
}

fn removable(instr: &MirInstr, effect: &Effect, after: &[bool], safe: &[bool]) -> bool {
    let pure_writer = matches!(
        instr,
        MirInstr::Store { .. }
            | MirInstr::StoreBe { .. }
            | MirInstr::Zero { .. }
            | MirInstr::MemCopy { .. }
            | MirInstr::VectorBinary { .. }
            | MirInstr::VectorSimd { .. }
            | MirInstr::VectorUnary { .. }
            | MirInstr::ShuffleLut { .. }
    );
    if !pure_writer || effect.writes.is_empty() {
        return false;
    }
    effect.writes.iter().all(|write| {
        let slot = write.slot.index();
        safe.get(slot).copied().unwrap_or(false) && !after.get(slot).copied().unwrap_or(true)
    })
}

fn remove_dead_writes(
    function: &mut MirFunction,
    effects: &[Vec<Effect>],
    liveness: &Liveness,
    safe: &[bool],
) -> bool {
    let mut changed = false;
    for block_index in 0..function.blocks.len() {
        let original = std::mem::take(&mut function.blocks[block_index].instrs);
        let mut kept = Vec::with_capacity(original.len());
        for (position, instr) in original.into_iter().enumerate() {
            let effect = effects.get(block_index).and_then(|row| row.get(position));
            let after = liveness
                .after
                .get(block_index)
                .and_then(|row| row.get(position));
            let dead = match (effect, after) {
                (Some(effect), Some(after)) => removable(&instr, effect, after, safe),
                _ => false,
            };
            if dead {
                changed = true;
            } else {
                kept.push(instr);
            }
        }
        function.blocks[block_index].instrs = kept;
    }
    changed
}

pub fn rewrite_dead_buffers(function: &mut MirFunction, info: &AddrInfo) -> bool {
    let mut changed = elide_self_copies(function, info);
    let safe = analyze_safety(function, info);
    if safe.is_empty() {
        return changed;
    }
    let effects = analyze_effects(function, info);
    let liveness = compute(function, &effects, &safe);
    if remove_dead_writes(function, &effects, &liveness, &safe) {
        changed = true;
    }
    changed
}
