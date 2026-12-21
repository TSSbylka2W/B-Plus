use super::opt_slot_analysis::{Analysis, Base, BaseDef, UseKind};
use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr};
use std::collections::HashMap;
struct Candidate {
    slot: MirSlotId,
    source: MirVReg,
}
pub fn forward_slot_copies(function: &mut MirFunction) {
    let analysis = Analysis::build(function);
    for block_index in 0..function.blocks.len() {
        let original = std::mem::take(&mut function.blocks[block_index].instrs);
        let kept = rewrite_block(&original, block_index, &analysis);
        function.blocks[block_index].instrs = kept;
    }
}
fn rewrite_block(original: &[MirInstr], block: usize, analysis: &Analysis) -> Vec<MirInstr> {
    let mut kept = Vec::with_capacity(original.len());
    let mut slot_alias: HashMap<MirSlotId, MirVReg> = HashMap::new();
    let mut vreg_alias: HashMap<MirVReg, MirVReg> = HashMap::new();
    for (pos, instr) in original.iter().enumerate() {
        if let MirInstr::SlotAddr { dest, slot } = instr
            && let Some(source) = slot_alias.get(slot).copied()
        {
            let source = resolve(&vreg_alias, source);
            vreg_alias.insert(*dest, source);
            continue;
        }
        if let MirInstr::MemCopy {
            dest,
            source,
            bytes,
        } = instr
            && *bytes > 0
            && let Some(candidate) =
                plan_copy(original, block, pos, *dest, *source, analysis, &vreg_alias)
        {
            slot_alias.insert(candidate.slot, candidate.source);
            continue;
        }
        let mut rewritten = instr.clone();
        if !vreg_alias.is_empty() {
            rewrite_uses(&mut rewritten, &vreg_alias);
        }
        kept.push(rewritten);
    }
    kept
}

fn plan_copy(
    original: &[MirInstr],
    block: usize,
    pos: usize,
    dest: MirVReg,
    raw_source: MirVReg,
    analysis: &Analysis,
    vreg_alias: &HashMap<MirVReg, MirVReg>,
) -> Option<Candidate> {
    let (slot, def_block, def_pos) = analysis.slot_of_vreg.get(&dest).copied()?;
    if def_block != block || def_pos >= pos {
        return None;
    }
    if analysis.def_counts.get(dest.index()).copied() != Some(1) {
        return None;
    }
    let last_read = check_slot_reads(analysis, slot, block, pos, dest)?;
    let source = resolve(vreg_alias, raw_source);
    let (source_block, source_pos) = analysis.def_locs.get(&source).copied()?;
    if source_block != block || source_pos >= pos {
        return None;
    }
    let source_base = base_of(source, &analysis.base_defs);
    if last_read > pos
        && conflicts(
            original,
            pos + 1,
            last_read,
            source_base,
            &analysis.base_defs,
        )
    {
        return None;
    }
    Some(Candidate { slot, source })
}

fn check_slot_reads(
    analysis: &Analysis,
    slot: MirSlotId,
    block: usize,
    pos: usize,
    dest: MirVReg,
) -> Option<usize> {
    let defs = analysis.slot_defs.get(&slot)?;
    let mut last_read = pos;
    let mut saw_dest_write = false;
    for def in defs {
        if def.block != block {
            let escapes = analysis.uses(def.vreg).is_some_and(|uses| {
                uses.iter().any(|usage| {
                    let (use_block, use_pos, kind) = Analysis::visible_use(usage);
                    kind != UseKind::Write || (use_block == block && use_pos >= pos)
                })
            });
            if escapes {
                return None;
            }
            continue;
        }
        if def.pos == pos {
            return None;
        }
        if def.pos < pos && def.vreg != dest {
            return None;
        }
        let Some(uses) = analysis.uses(def.vreg) else {
            continue;
        };
        for usage in uses {
            let (use_block, use_pos, kind) = Analysis::visible_use(usage);
            if use_block != block {
                return None;
            }
            if use_pos == pos {
                if def.vreg == dest && kind == UseKind::Write && !saw_dest_write {
                    saw_dest_write = true;
                    continue;
                }
                return None;
            }
            if use_pos < pos || kind != UseKind::Read {
                return None;
            }
            last_read = last_read.max(use_pos);
        }
    }
    if saw_dest_write {
        Some(last_read)
    } else {
        None
    }
}

fn conflicts(
    instrs: &[MirInstr],
    start: usize,
    end: usize,
    source: Option<Base>,
    base_defs: &HashMap<MirVReg, BaseDef>,
) -> bool {
    for q in start..=end {
        let Some(instr) = instrs.get(q) else {
            break;
        };
        let Some(write) = write_base(instr, base_defs) else {
            continue;
        };
        match (source, write) {
            (Some(left), WriteTarget::Base(right)) if left == right => return true,
            (Some(_), WriteTarget::Base(_)) => {}
            _ => return true,
        }
    }
    false
}

enum WriteTarget {
    Unknown,
    Base(Base),
}

fn write_base(instr: &MirInstr, base_defs: &HashMap<MirVReg, BaseDef>) -> Option<WriteTarget> {
    match instr {
        MirInstr::MemCopy { dest, .. }
        | MirInstr::VectorBinary { dest, .. }
        | MirInstr::VectorUnary { dest, .. } => Some(base_target(*dest, base_defs)),
        MirInstr::Zero { address, .. }
        | MirInstr::Store { address, .. }
        | MirInstr::StoreBe { address, .. } => Some(base_target(*address, base_defs)),
        MirInstr::Call { .. } | MirInstr::Opaque { .. } | MirInstr::ReadEvent { .. } => {
            Some(WriteTarget::Unknown)
        }
        _ => None,
    }
}

fn base_target(reg: MirVReg, defs: &HashMap<MirVReg, BaseDef>) -> WriteTarget {
    base_of(reg, defs).map_or(WriteTarget::Unknown, WriteTarget::Base)
}

fn base_of(reg: MirVReg, defs: &HashMap<MirVReg, BaseDef>) -> Option<Base> {
    let mut current = reg;
    for _ in 0..32 {
        match defs.get(&current).copied()? {
            BaseDef::Slot(slot) => return Some(Base::Slot(slot)),
            BaseDef::Global(global) => return Some(Base::Global(global)),
            BaseDef::Derived(base) => current = base,
            BaseDef::Unknown => return None,
        }
    }
    None
}

fn resolve(aliases: &HashMap<MirVReg, MirVReg>, reg: MirVReg) -> MirVReg {
    let mut current = reg;
    for _ in 0..32 {
        let Some(next) = aliases.get(&current).copied() else {
            break;
        };
        if next == current {
            break;
        }
        current = next;
    }
    current
}

fn rewrite_uses(instr: &mut MirInstr, aliases: &HashMap<MirVReg, MirVReg>) {
    let fix = |reg: &mut MirVReg| {
        *reg = resolve(aliases, *reg);
    };
    match instr {
        MirInstr::Copy { source, .. } => fix(source),
        MirInstr::Binary { left, right, .. } | MirInstr::VectorCompare { left, right, .. } => {
            fix(left);
            fix(right);
        }
        MirInstr::VectorBinary {
            dest, left, right, ..
        } => {
            fix(dest);
            fix(left);
            fix(right);
        }
        MirInstr::VectorUnary { dest, operand, .. } => {
            fix(dest);
            fix(operand);
        }
        MirInstr::ScanEq { source, byte, .. } => {
            fix(source);
            fix(byte);
        }
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            fix(dest);
            fix(data);
            fix(table);
        }
        MirInstr::Unary { operand, .. } | MirInstr::Cast { operand, .. } => fix(operand),
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            fix(callee);
            for arg in args {
                fix(arg);
            }
            if let Some(value) = sret {
                fix(value);
            }
        }
        MirInstr::Offset { base, .. }
        | MirInstr::Load { address: base, .. }
        | MirInstr::LoadBe { address: base, .. }
        | MirInstr::Zero { address: base, .. } => fix(base),
        MirInstr::Index { base, index, .. } => {
            fix(base);
            fix(index);
        }
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            fix(address);
            fix(value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            fix(dest);
            fix(source);
        }
        MirInstr::BoundsCheck { index, length } => {
            fix(index);
            fix(length);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            fix(condition);
            fix(then_value);
            fix(else_value);
        }
        MirInstr::Prefetch { address, .. } => fix(address),
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
    }
}
