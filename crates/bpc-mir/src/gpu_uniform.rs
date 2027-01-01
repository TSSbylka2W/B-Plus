use crate::gpu_call::{GpuCalls, call_builtin};
use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::HashMap;

pub struct Uniformity {
    pub barrier_blocks: Vec<usize>,
}

pub fn analyze(
    function: &MirFunction,
    refs: &HashMap<MirVReg, FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> Uniformity {
    let count = function.blocks.len();
    let calls = GpuCalls {
        builtins: builtins.clone(),
        refs,
    };
    let entries = uniform_entries(function, refs, builtins);
    let exits = crate::gpu_cfg::can_exit(function);
    let post = crate::gpu_cfg::postdominators(function);
    let reachable = crate::gpu_cfg::reachable(function);
    let mut divergent = vec![false; count];
    for (block, seen) in reachable.iter().enumerate() {
        if !*seen {
            continue;
        }
        let Some(entry) = entries.get(block).and_then(Option::as_ref) else {
            continue;
        };
        let state = transfer_block(function, block, entry, &calls);
        let Some(MirTerminator::Branch { condition, .. }) = function
            .blocks
            .get(block)
            .and_then(|item| item.terminator.as_ref())
        else {
            continue;
        };
        if state.get(condition).copied().unwrap_or(false) {
            continue;
        }
        let join = crate::gpu_cfg::immediate_postdominator(block, &post, &exits);
        for (index, marked) in crate::gpu_cfg::control_dependent(function, block, join)
            .into_iter()
            .enumerate()
        {
            if marked {
                divergent[index] = true;
            }
        }
    }
    let mut barrier_blocks = Vec::new();
    for block in 0..count {
        if !reachable[block] || !divergent[block] {
            continue;
        }
        if function.blocks[block]
            .instrs
            .iter()
            .any(|instr| call_builtin(instr, refs, builtins) == Some(BuiltinFunction::GpuBarrier))
        {
            barrier_blocks.push(block);
        }
    }
    Uniformity { barrier_blocks }
}

fn uniform_entries(
    function: &MirFunction,
    refs: &HashMap<MirVReg, FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> Vec<Option<HashMap<MirVReg, bool>>> {
    let count = function.blocks.len();
    let mut entries: Vec<Option<HashMap<MirVReg, bool>>> = vec![None; count];
    let entry = function.entry.index();
    if entry >= count {
        return entries;
    }
    let mut initial = HashMap::new();
    for param in &function.params {
        initial.insert(*param, true);
    }
    if let Some(sret) = function.sret {
        initial.insert(sret, true);
    }
    entries[entry] = Some(initial);
    let calls = GpuCalls {
        builtins: builtins.clone(),
        refs,
    };
    for _ in 0..128 {
        let mut changed = false;
        for block in 0..count {
            let Some(input) = entries[block].clone() else {
                continue;
            };
            let output = transfer_block(function, block, &input, &calls);
            for next in crate::gpu_cfg::successors(function, block) {
                changed |= join_entry(&mut entries[next], &output);
            }
        }
        if !changed {
            break;
        }
    }
    entries
}

fn join_entry(
    target: &mut Option<HashMap<MirVReg, bool>>,
    incoming: &HashMap<MirVReg, bool>,
) -> bool {
    let Some(target) = target else {
        *target = Some(incoming.clone());
        return true;
    };
    let before = target.len();
    target.retain(|reg, value| incoming.get(reg).is_some_and(|other| *other && *value));
    target.len() != before
}

fn transfer_block(
    function: &MirFunction,
    index: usize,
    input: &HashMap<MirVReg, bool>,
    calls: &GpuCalls<'_>,
) -> HashMap<MirVReg, bool> {
    let mut state = input.clone();
    let Some(block) = function.blocks.get(index) else {
        return state;
    };
    for instr in &block.instrs {
        let Some(dest) = crate::opt::defined_vreg(instr) else {
            continue;
        };
        let value = uniform_value(instr, &state, calls);
        state.insert(dest, value);
    }
    state
}

fn uniform_value(instr: &MirInstr, state: &HashMap<MirVReg, bool>, calls: &GpuCalls<'_>) -> bool {
    match instr {
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. } => true,
        MirInstr::Call { callee, args, .. } => calls
            .at(*callee)
            .is_some_and(|kind| builtin_uniform(kind, args, state)),
        MirInstr::ReadEvent { .. } | MirInstr::Opaque { .. } => false,
        _ => crate::opt_string_cfg::instr_uses(instr)
            .iter()
            .all(|reg| state.get(reg).copied().unwrap_or(false)),
    }
}

fn builtin_uniform(
    kind: BuiltinFunction,
    args: &[MirVReg],
    state: &HashMap<MirVReg, bool>,
) -> bool {
    match kind {
        BuiltinFunction::GpuThreadX
        | BuiltinFunction::GpuThreadY
        | BuiltinFunction::GpuThreadZ
        | BuiltinFunction::GpuGlobalId
        | BuiltinFunction::GpuClock
        | BuiltinFunction::GpuAtomicAddI64
        | BuiltinFunction::GpuAtomicAddF32
        | BuiltinFunction::GpuAtomicCasI64 => false,
        BuiltinFunction::GpuBlockX
        | BuiltinFunction::GpuBlockY
        | BuiltinFunction::GpuBlockZ
        | BuiltinFunction::GpuBlockDimX
        | BuiltinFunction::GpuBlockDimY
        | BuiltinFunction::GpuBlockDimZ
        | BuiltinFunction::GpuGridDimX
        | BuiltinFunction::GpuGridDimY
        | BuiltinFunction::GpuGridDimZ
        | BuiltinFunction::GpuSharedBase
        | BuiltinFunction::GpuBarrier => true,
        _ => args
            .iter()
            .all(|reg| state.get(reg).copied().unwrap_or(false)),
    }
}

pub fn has_gpu_builtin(
    function: &MirFunction,
    refs: &HashMap<MirVReg, FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    function.blocks.iter().any(|block| {
        block
            .instrs
            .iter()
            .any(|instr| call_builtin(instr, refs, builtins).is_some_and(is_gpu_kind))
    })
}

pub fn is_gpu_kind(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::GpuGlobalId
            | BuiltinFunction::GpuThreadX
            | BuiltinFunction::GpuThreadY
            | BuiltinFunction::GpuThreadZ
            | BuiltinFunction::GpuBlockX
            | BuiltinFunction::GpuBlockY
            | BuiltinFunction::GpuBlockZ
            | BuiltinFunction::GpuBlockDimX
            | BuiltinFunction::GpuBlockDimY
            | BuiltinFunction::GpuBlockDimZ
            | BuiltinFunction::GpuGridDimX
            | BuiltinFunction::GpuGridDimY
            | BuiltinFunction::GpuGridDimZ
            | BuiltinFunction::GpuBarrier
            | BuiltinFunction::GpuSharedBase
            | BuiltinFunction::GpuClock
            | BuiltinFunction::GpuAtomicAddI64
            | BuiltinFunction::GpuAtomicAddF32
            | BuiltinFunction::GpuAtomicCasI64
    ) || matches!(
        kind,
        BuiltinFunction::GpuSqrt
            | BuiltinFunction::GpuRsqrt
            | BuiltinFunction::GpuExp2
            | BuiltinFunction::GpuLog2
            | BuiltinFunction::GpuSin
            | BuiltinFunction::GpuCos
            | BuiltinFunction::GpuTanh
            | BuiltinFunction::GpuRcp
            | BuiltinFunction::GpuFloor
            | BuiltinFunction::GpuAbs
            | BuiltinFunction::GpuMin
            | BuiltinFunction::GpuMax
            | BuiltinFunction::GpuFma
            | BuiltinFunction::GpuPopc
            | BuiltinFunction::GpuDp4a
    )
}
