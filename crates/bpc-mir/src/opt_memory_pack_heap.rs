use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr, MirSlot};
use crate::opt_inline::resolve_functions;
use crate::opt_memory_pack_scan::{Candidate, MAX_PROMOTIONS, find_candidate};
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::HashMap;

fn remove_frees(
    function: &mut MirFunction,
    pointer: MirVReg,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) {
    let resolved = resolve_functions(function);
    for block in &mut function.blocks {
        block.instrs.retain(|instr| {
            let MirInstr::Call { callee, args, .. } = instr else {
                return true;
            };
            let is_free = resolved
                .get(callee)
                .and_then(|id| builtins.get(id).copied())
                == Some(BuiltinFunction::MemFree);
            !(is_free && args.len() == 1 && args[0] == pointer)
        });
    }
}

fn apply_candidate(
    function: &mut MirFunction,
    candidate: &Candidate,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    let Some(bytes) = u32::try_from(candidate.size).ok() else {
        return false;
    };
    let Some(position) = function
        .blocks
        .get(candidate.block)
        .map(|block| block.instrs.get(candidate.position).is_some())
    else {
        return false;
    };
    if !position {
        return false;
    }
    let slot = MirSlotId::new(function.slots.len());
    function.slots.push(MirSlot {
        bytes,
        align: if bytes >= 32 { 64 } else { 8 },
        unique: false,
        disjoint: false,
    });
    let replacement = [
        MirInstr::SlotAddr {
            dest: candidate.pointer,
            slot,
        },
        MirInstr::Zero {
            address: candidate.pointer,
            bytes: candidate.size,
        },
    ];
    let Some(block) = function.blocks.get_mut(candidate.block) else {
        return false;
    };
    block
        .instrs
        .splice(candidate.position..=candidate.position, replacement);
    remove_frees(function, candidate.pointer, builtins);
    true
}

pub fn promote_heap_allocations(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    let mut changed = false;
    for _ in 0..MAX_PROMOTIONS {
        let Some(candidate) = find_candidate(function, builtins) else {
            break;
        };
        if !apply_candidate(function, &candidate, builtins) {
            break;
        }
        changed = true;
    }
    changed
}
