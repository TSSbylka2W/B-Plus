use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use crate::opt_inline::resolve_functions;
use crate::opt_loop::find_loops;
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_typecheck::Ty;
use std::collections::HashMap;

fn atomic_kind(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::AtomicLoad
            | BuiltinFunction::AtomicStore
            | BuiltinFunction::AtomicAdd
            | BuiltinFunction::AtomicCas
            | BuiltinFunction::AtomicFence
    )
}

fn call_kinds(
    function: &MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    resolved: &HashMap<MirVReg, FunctionId>,
) -> Vec<(usize, BuiltinFunction)> {
    let mut calls = Vec::new();
    for (block_index, block) in function.blocks.iter().enumerate() {
        for instr in &block.instrs {
            let MirInstr::Call { callee, .. } = instr else {
                continue;
            };
            let Some(kind) = resolved
                .get(callee)
                .and_then(|id| builtins.get(id).copied())
            else {
                continue;
            };
            calls.push((block_index, kind));
        }
    }
    calls
}

fn loop_regions(function: &MirFunction) -> Vec<Vec<usize>> {
    let mut regions: Vec<Vec<usize>> = find_loops(function)
        .into_iter()
        .map(|region| region.nodes)
        .collect();
    for (index, block) in function.blocks.iter().enumerate() {
        let self_loop = match block.terminator.as_ref() {
            Some(MirTerminator::Goto(target)) => target.index() == index,
            Some(MirTerminator::Branch {
                then_block,
                else_block,
                ..
            }) => then_block.index() == index || else_block.index() == index,
            _ => false,
        };
        if self_loop {
            regions.push(vec![index]);
        }
    }
    regions.sort();
    regions.dedup();
    regions
}

fn function_type() -> Ty {
    Ty::Fn {
        params: Vec::new(),
        ret: Box::new(Ty::Void),
    }
}

fn insert_pause(function: &mut MirFunction, block_index: usize, pause_id: FunctionId) -> bool {
    if block_index >= function.blocks.len() {
        return false;
    }
    let dest = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo::plain(function_type()));
    let Some(block) = function.blocks.get_mut(block_index) else {
        return false;
    };
    block.instrs.push(MirInstr::FuncAddr {
        dest,
        function: pause_id,
    });
    block.instrs.push(MirInstr::Call {
        dest: None,
        callee: dest,
        args: Vec::new(),
        sret: None,
    });
    true
}

pub fn vectorize_matches(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    let Some(pause_id) = builtins
        .iter()
        .find_map(|(id, kind)| (*kind == BuiltinFunction::CpuPause).then_some(*id))
    else {
        return false;
    };
    let regions = loop_regions(function);
    if regions.is_empty() {
        return false;
    }
    let resolved = resolve_functions(function);
    let calls = call_kinds(function, builtins, &resolved);
    let mut targets: Vec<usize> = Vec::new();
    for region in &regions {
        let mut has_atomic = false;
        let mut has_pause = false;
        let mut atomic_block: Option<usize> = None;
        for &(block_index, kind) in &calls {
            if !region.contains(&block_index) {
                continue;
            }
            if atomic_kind(kind) && atomic_block.is_none() {
                atomic_block = Some(block_index);
                has_atomic = true;
            }
            if kind == BuiltinFunction::CpuPause {
                has_pause = true;
            }
        }
        if has_atomic
            && !has_pause
            && let Some(block_index) = atomic_block
            && !targets.contains(&block_index)
        {
            targets.push(block_index);
        }
    }
    targets.sort_unstable();
    let mut changed = false;
    for block_index in targets {
        if insert_pause(function, block_index, pause_id) {
            changed = true;
        }
    }
    changed
}
