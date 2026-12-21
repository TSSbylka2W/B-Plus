use crate::ir::MirFunction;
use crate::opt_memory_pack_addr::AddrInfo;
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::HashMap;

pub fn optimize_memory_pack(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    let mut changed = false;
    let info = AddrInfo::analyze(function);
    if crate::opt_memory_pack_rewrite::rewrite_dead_buffers(function, &info) {
        changed = true;
    }
    if crate::opt_memory_pack_heap::promote_heap_allocations(function, builtins) {
        changed = true;
    }
    let info = AddrInfo::analyze(function);
    if crate::opt_memory_pack_color::color_slots(function, &info) {
        changed = true;
    }
    let info = AddrInfo::analyze(function);
    if crate::opt_memory_pack_hot::reorder_hot(function, &info) {
        changed = true;
    }
    changed
}
