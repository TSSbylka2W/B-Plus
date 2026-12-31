use crate::gpu_affine::{
    Affine, GLOBAL_ID, State, THREAD_X, THREAD_Y, THREAD_Z, transfer_block, transfer_instr,
};
use crate::gpu_call::GpuCalls;
use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::{BTreeSet, HashMap};

#[path = "gpu_race_alias.rs"]
mod alias_impl;

const MAX_EPOCH: usize = 32;

#[derive(Clone)]
struct Access {
    block: usize,
    affine: Option<Affine>,
    width: u64,
    write: bool,
    atomic: bool,
    epochs: BTreeSet<usize>,
}

pub fn analyze(
    function: &MirFunction,
    refs: &HashMap<MirVReg, FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> Vec<String> {
    let calls = GpuCalls {
        builtins: builtins.clone(),
        refs,
    };
    let entries = entry_states(function, &calls);
    let mut accesses = Vec::new();
    let mut access_at = HashMap::new();
    collect_accesses(function, &entries, &calls, &mut accesses, &mut access_at);
    if accesses.is_empty() {
        return Vec::new();
    }
    compute_epochs(function, &calls, &access_at, &mut accesses);
    let active = active_threads(function, &calls);
    alias_impl::conflicts(function, &accesses, &active)
}

fn entry_states(function: &MirFunction, calls: &GpuCalls<'_>) -> Vec<Option<State>> {
    let count = function.blocks.len();
    let mut entries: Vec<Option<State>> = vec![None; count];
    let entry = function.entry.index();
    if entry >= count {
        return entries;
    }
    entries[entry] = Some(State::initial(function));
    for _ in 0..256 {
        let mut changed = false;
        for block in 0..count {
            let Some(input) = entries[block].clone() else {
                continue;
            };
            let output = transfer_block(function, block, &input, calls);
            for next in crate::gpu_cfg::successors(function, block) {
                changed |= join_state(&mut entries[next], &output);
            }
        }
        if !changed {
            break;
        }
    }
    entries
}

fn join_state(target: &mut Option<State>, incoming: &State) -> bool {
    let Some(target) = target else {
        *target = Some(incoming.clone());
        return true;
    };
    let old_values = target.values.len();
    let old_shared = target.shared.len();
    let values = incoming.values.clone();
    target
        .values
        .retain(|reg, value| values.get(reg) == Some(value));
    let shared = incoming.shared.clone();
    target.shared.retain(|reg| shared.contains(reg));
    target.values.len() != old_values || target.shared.len() != old_shared
}

fn collect_accesses(
    function: &MirFunction,
    entries: &[Option<State>],
    calls: &GpuCalls<'_>,
    accesses: &mut Vec<Access>,
    access_at: &mut HashMap<(usize, usize), usize>,
) {
    let reachable = crate::gpu_cfg::reachable(function);
    for (block, seen) in reachable.iter().enumerate() {
        if !*seen {
            continue;
        }
        let Some(input) = entries.get(block).and_then(Option::as_ref).cloned() else {
            continue;
        };
        let mut state: State = input;
        if let Some(item) = function.blocks.get(block) {
            for (position, instr) in item.instrs.iter().enumerate() {
                for access in accesses_of(instr, block, &state, calls) {
                    let index = accesses.len();
                    access_at.insert((block, position), index);
                    accesses.push(access);
                }
                transfer_instr(instr, &mut state, calls);
            }
        }
    }
}

fn accesses_of(
    instr: &MirInstr,
    block: usize,
    state: &State,
    calls: &GpuCalls<'_>,
) -> Vec<Access> {
    let mut result = Vec::new();
    match instr {
        MirInstr::Load { address, ty, .. } => {
            if state.shared.contains(address) {
                result.push(access(block, state, *address, width(ty), false));
            }
        }
        MirInstr::Store { address, ty, .. } => {
            if state.shared.contains(address) {
                result.push(access(block, state, *address, width(ty), true));
            }
        }
        MirInstr::LoadBe { address, kind, .. } => {
            if state.shared.contains(address) {
                result.push(access(block, state, *address, kind.size(), false));
            }
        }
        MirInstr::StoreBe { address, kind, .. } => {
            if state.shared.contains(address) {
                result.push(access(block, state, *address, kind.size(), true));
            }
        }
        MirInstr::Zero { address, bytes } => {
            if state.shared.contains(address) {
                result.push(access(block, state, *address, *bytes, true));
            }
        }
        MirInstr::MemCopy {
            dest,
            source,
            bytes,
        } => {
            if state.shared.contains(dest) {
                result.push(access(block, state, *dest, *bytes, true));
            }
            if state.shared.contains(source) {
                result.push(access(block, state, *source, *bytes, false));
            }
        }
        MirInstr::Call { callee, args, .. } => {
            if let Some(kind) = calls.at(*callee)
                && is_atomic(kind)
                && let Some(address) = args.first()
                && state.shared.contains(address)
            {
                let mut item = access(block, state, *address, 8, true);
                item.atomic = true;
                result.push(item);
            }
        }
        _ => {}
    }
    result
}

fn access(block: usize, state: &State, address: MirVReg, width: u64, write: bool) -> Access {
    Access {
        block,
        affine: state.values.get(&address).cloned(),
        width,
        write,
        atomic: false,
        epochs: BTreeSet::new(),
    }
}

fn width(ty: &bpc_typecheck::Ty) -> u64 {
    ty.fixed_bytes().unwrap_or(8)
}

fn is_atomic(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::GpuAtomicAddI64
            | BuiltinFunction::GpuAtomicAddF32
            | BuiltinFunction::GpuAtomicCasI64
    )
}

fn is_barrier(instr: &MirInstr, calls: &GpuCalls<'_>) -> bool {
    matches!(
        instr,
        MirInstr::Call { callee, .. } if calls.at(*callee) == Some(BuiltinFunction::GpuBarrier)
    )
}

fn compute_epochs(
    function: &MirFunction,
    calls: &GpuCalls<'_>,
    access_at: &HashMap<(usize, usize), usize>,
    accesses: &mut [Access],
) {
    let count = function.blocks.len();
    let entry = function.entry.index();
    if entry >= count {
        return;
    }
    let mut incoming: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); count];
    incoming[entry].insert(0);
    for _ in 0..2048 {
        let mut changed = false;
        for block in 0..count {
            let starts = incoming[block].clone();
            if starts.is_empty() {
                continue;
            }
            let Some(item) = function.blocks.get(block) else {
                continue;
            };
            for start in starts {
                let mut epoch = start;
                for (position, instr) in item.instrs.iter().enumerate() {
                    if let Some(index) = access_at.get(&(block, position))
                        && let Some(access) = accesses.get_mut(*index)
                        && access.epochs.insert(epoch)
                    {
                        changed = true;
                    }
                    if is_barrier(instr, calls) {
                        epoch = epoch.saturating_add(1).min(MAX_EPOCH);
                    }
                }
                for next in crate::gpu_cfg::successors(function, block) {
                    if incoming[next].insert(epoch) {
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
}

fn active_threads(function: &MirFunction, calls: &GpuCalls<'_>) -> Vec<u32> {
    let mut active = Vec::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            let MirInstr::Call { callee, .. } = instr else {
                continue;
            };
            let Some(kind) = calls.at(*callee) else {
                continue;
            };
            let key = match kind {
                BuiltinFunction::GpuThreadX => Some(THREAD_X),
                BuiltinFunction::GpuThreadY => Some(THREAD_Y),
                BuiltinFunction::GpuThreadZ => Some(THREAD_Z),
                BuiltinFunction::GpuGlobalId => Some(GLOBAL_ID),
                _ => None,
            };
            if let Some(key) = key
                && !active.contains(&key)
            {
                active.push(key);
            }
        }
    }
    active
}

