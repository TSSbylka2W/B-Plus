use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirFunction, MirInstr, MirProgram, MirVRegInfo};
use crate::opt_inline_policy::{classify_residual, inlineable};
use crate::opt_inline_remap::remap_blocks;
use crate::opt_telemetry::{record_applied, record_failure, record_run};
use bpc_hir::FunctionId;
use std::collections::{HashMap, HashSet};

pub const MAX_ROUNDS: usize = 4;
pub const MAX_INLINE_PER_FUNCTION: usize = 64;
const MAX_CALLER_BLOCKS: usize = 1_024;
const MAX_CALLER_INSTRS: usize = 12_000;
const MAX_CALLER_VREGS: usize = 8_000;
const MAX_CALLEE_INSTRS: usize = 150;

pub fn inline_program(program: &mut MirProgram) -> HashSet<FunctionId> {
    record_run("inline");
    let builtins: HashSet<FunctionId> = program.builtins.iter().map(|(id, _)| *id).collect();
    let mut dirty = HashSet::new();
    for _ in 0..MAX_ROUNDS {
        let snapshot = program.functions.clone();
        let targets: HashMap<FunctionId, usize> = snapshot
            .iter()
            .enumerate()
            .filter(|(_, function)| !function.secret)
            .map(|(index, function)| (function.id, index))
            .collect();
        let mut changed = false;
        for caller in &mut program.functions {
            if caller.secret || caller.name == "__bpc_main" {
                continue;
            }
            if inline_calls(caller, &snapshot, &targets, &builtins) {
                dirty.insert(caller.id);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let snapshot = program.functions.clone();
    let targets: HashMap<FunctionId, usize> = snapshot
        .iter()
        .enumerate()
        .filter(|(_, function)| !function.secret)
        .map(|(index, function)| (function.id, index))
        .collect();
    for caller in &snapshot {
        if caller.secret || caller.name == "__bpc_main" {
            continue;
        }
        classify_residual(caller, &snapshot, &targets, &builtins);
    }
    dirty
}

fn inline_calls(
    caller: &mut MirFunction,
    callees: &[MirFunction],
    targets: &HashMap<FunctionId, usize>,
    builtins: &HashSet<FunctionId>,
) -> bool {
    let mut any = false;
    for _ in 0..MAX_INLINE_PER_FUNCTION {
        if !caller_within_budget(caller) {
            break;
        }
        let Some((block_index, position, callee_id)) =
            find_site(caller, callees, targets, builtins)
        else {
            break;
        };
        let Some(target) = targets
            .get(&callee_id)
            .and_then(|index| callees.get(*index))
        else {
            break;
        };
        if !inline_site(caller, block_index, position, target) {
            record_failure("inline", "inline_site");
            break;
        }
        record_applied("inline", 1);
        any = true;
    }
    any
}

fn caller_within_budget(caller: &MirFunction) -> bool {
    if caller.blocks.len() > MAX_CALLER_BLOCKS || caller.vregs.len() > MAX_CALLER_VREGS {
        return false;
    }
    let instrs: usize = caller.blocks.iter().map(|block| block.instrs.len()).sum();
    instrs <= MAX_CALLER_INSTRS
}

fn find_site(
    caller: &MirFunction,
    callees: &[MirFunction],
    targets: &HashMap<FunctionId, usize>,
    builtins: &HashSet<FunctionId>,
) -> Option<(usize, usize, FunctionId)> {
    let resolved = resolve_functions(caller);
    for (block_index, block) in caller.blocks.iter().enumerate() {
        for (position, instr) in block.instrs.iter().enumerate() {
            let MirInstr::Call { callee, args, .. } = instr else {
                continue;
            };
            let Some(id) = resolved.get(callee).copied() else {
                continue;
            };
            if id == caller.id || builtins.contains(&id) {
                continue;
            }
            let Some(target) = targets.get(&id).and_then(|index| callees.get(*index)) else {
                continue;
            };
            if args.len() != target.params.len() {
                continue;
            }
            let target_instrs: usize = target.blocks.iter().map(|block| block.instrs.len()).sum();
            if target_instrs > MAX_CALLEE_INSTRS {
                continue;
            }
            if inlineable(target, callees, targets, builtins).is_err() {
                continue;
            }
            return Some((block_index, position, id));
        }
    }
    None
}

pub fn resolve_functions(function: &MirFunction) -> HashMap<MirVReg, FunctionId> {
    let mut counts = vec![0_u32; function.vregs.len()];
    for param in &function.params {
        bump(&mut counts, *param);
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr) {
                bump(&mut counts, dest);
            }
        }
    }
    let mut map = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::FuncAddr { dest, function } = instr
                && counts.get(dest.index()).copied() == Some(1)
            {
                map.insert(*dest, *function);
            }
        }
    }
    for _ in 0..8 {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                if let MirInstr::Copy { dest, source } = instr
                    && !map.contains_key(dest)
                    && counts.get(dest.index()).copied() == Some(1)
                    && let Some(target) = map.get(source).copied()
                {
                    map.insert(*dest, target);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    map
}

fn bump(counts: &mut [u32], reg: MirVReg) {
    if let Some(slot) = counts.get_mut(reg.index()) {
        *slot = slot.saturating_add(1);
    }
}

fn inline_site(
    caller: &mut MirFunction,
    block_index: usize,
    position: usize,
    target: &MirFunction,
) -> bool {
    let lowered = if target.algebra != bpc_hir::AlgebraMode::None || target.neuro_flags.saturating()
    {
        let mut clone = target.clone();
        crate::opt_algebra_simd::lower_vector_simd(&mut clone);
        Some(clone)
    } else {
        None
    };
    let target = lowered.as_ref().map_or(target, |lowered| lowered);
    let Some(MirInstr::Call {
        dest, args, sret, ..
    }) = caller
        .blocks
        .get(block_index)
        .and_then(|block| block.instrs.get(position))
        .cloned()
    else {
        return false;
    };
    if args.len() != target.params.len() {
        return false;
    }
    let mut map = allocate_map(caller, target);
    if let (Some(callee_sret), Some(call_sret)) = (target.sret, sret) {
        map.insert(callee_sret, call_sret);
    }
    let slot_base = caller.slots.len();
    caller.slots.extend(target.slots.iter().cloned());
    let Some(param_copies) = param_copies(target, &args, &map) else {
        return false;
    };
    let continuation = MirBlockId::new(caller.blocks.len());
    let first_callee_block = MirBlockId::new(caller.blocks.len().saturating_add(1));
    let remapped = remap_blocks(
        target,
        &map,
        first_callee_block,
        continuation,
        dest,
        slot_base,
    );
    let Some(old) = caller.blocks.get_mut(block_index).map(|block| {
        std::mem::replace(
            block,
            crate::ir::MirBlock {
                instrs: Vec::new(),
                terminator: None,
            },
        )
    }) else {
        return false;
    };
    let mut prefix: Vec<MirInstr> = old.instrs.iter().take(position).cloned().collect();
    prefix.extend(param_copies);
    let suffix = crate::ir::MirBlock {
        instrs: old.instrs.into_iter().skip(position + 1).collect(),
        terminator: old.terminator,
    };
    let Some(block) = caller.blocks.get_mut(block_index) else {
        return false;
    };
    block.instrs = prefix;
    let callee_entry = MirBlockId::new(
        first_callee_block
            .index()
            .saturating_add(target.entry.index()),
    );
    block.terminator = Some(crate::ir::MirTerminator::Goto(callee_entry));
    caller.blocks.push(suffix);
    caller.blocks.extend(remapped);
    true
}

fn allocate_map(caller: &mut MirFunction, target: &MirFunction) -> HashMap<MirVReg, MirVReg> {
    let mut map = HashMap::new();
    for (index, info) in target.vregs.iter().enumerate() {
        let fresh = MirVReg::new(caller.vregs.len());
        caller.vregs.push(MirVRegInfo {
            ty: info.ty.clone(),
            unique: false,
            disjoint: false,
        });
        map.insert(MirVReg::new(index), fresh);
    }
    map
}

fn param_copies(
    target: &MirFunction,
    args: &[MirVReg],
    map: &HashMap<MirVReg, MirVReg>,
) -> Option<Vec<MirInstr>> {
    let mut copies = Vec::with_capacity(target.params.len());
    for (callee_param, arg) in target.params.iter().zip(args) {
        let fresh = map.get(callee_param).copied()?;
        copies.push(MirInstr::Copy {
            dest: fresh,
            source: *arg,
        });
    }
    Some(copies)
}
