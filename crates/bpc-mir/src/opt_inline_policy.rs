use crate::ir::{MirFunction, MirInstr};
use crate::opt_telemetry::record_skip;
use bpc_hir::FunctionId;
use std::collections::{HashMap, HashSet};

pub const MAX_CALLEE_INSTRS: usize = 160;
pub const MAX_CALLEE_BLOCKS: usize = 24;

pub fn inlineable(
    callee: &MirFunction,
    callees: &[MirFunction],
    targets: &HashMap<FunctionId, usize>,
    builtins: &HashSet<FunctionId>,
) -> Result<(), &'static str> {
    if callee.secret {
        return Err("secret");
    }
    if callee.blocks.len() > MAX_CALLEE_BLOCKS {
        return Err("too_large");
    }
    let instrs: usize = callee.blocks.iter().map(|block| block.instrs.len()).sum();
    if instrs > MAX_CALLEE_INSTRS {
        return Err("too_large");
    }
    let resolved = crate::opt_inline::resolve_functions(callee);
    for block in &callee.blocks {
        for instr in &block.instrs {
            match instr {
                MirInstr::Opaque { .. } => return Err("Opaque"),
                MirInstr::Call {
                    callee: callee_reg, ..
                } => {
                    let Some(id) = resolved.get(callee_reg).copied() else {
                        return Err("unresolved");
                    };
                    if builtins.contains(&id) {
                        continue;
                    }
                    if id == callee.id {
                        return Err("recursion");
                    }
                    let Some(target) = targets.get(&id).and_then(|index| callees.get(*index))
                    else {
                        return Err("unresolved");
                    };
                    if target.secret {
                        return Err("secret");
                    }
                    let mut visited = HashSet::new();
                    visited.insert(callee.id);
                    if reaches(id, callee.id, callees, targets, builtins, &mut visited) {
                        return Err("recursion");
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn reaches(
    start: FunctionId,
    goal: FunctionId,
    callees: &[MirFunction],
    targets: &HashMap<FunctionId, usize>,
    builtins: &HashSet<FunctionId>,
    visited: &mut HashSet<FunctionId>,
) -> bool {
    if start == goal {
        return true;
    }
    if !visited.insert(start) {
        return false;
    }
    let Some(target) = targets.get(&start).and_then(|index| callees.get(*index)) else {
        return false;
    };
    if target.secret {
        return false;
    }
    let resolved = crate::opt_inline::resolve_functions(target);
    for block in &target.blocks {
        for instr in &block.instrs {
            let MirInstr::Call { callee, .. } = instr else {
                continue;
            };
            let Some(id) = resolved.get(callee).copied() else {
                continue;
            };
            if builtins.contains(&id) {
                continue;
            }
            if reaches(id, goal, callees, targets, builtins, visited) {
                return true;
            }
        }
    }
    false
}

pub fn classify_residual(
    caller: &MirFunction,
    callees: &[MirFunction],
    targets: &HashMap<FunctionId, usize>,
    builtins: &HashSet<FunctionId>,
) {
    let resolved = crate::opt_inline::resolve_functions(caller);
    for block in &caller.blocks {
        for instr in &block.instrs {
            let MirInstr::Call { callee, args, .. } = instr else {
                continue;
            };
            let Some(id) = resolved.get(callee).copied() else {
                record_skip("inline", "unresolved");
                continue;
            };
            if builtins.contains(&id) {
                continue;
            }
            if id == caller.id {
                record_skip("inline", "recursion");
                continue;
            }
            if callees.iter().any(|item| item.id == id && item.secret) {
                record_skip("inline", "secret");
                continue;
            }
            let Some(target) = targets.get(&id).and_then(|index| callees.get(*index)) else {
                record_skip("inline", "unknown_target");
                continue;
            };
            match inlineable(target, callees, targets, builtins) {
                Ok(()) if args.len() != target.params.len() => {
                    record_skip("inline", "argument_mismatch");
                }
                Ok(()) => record_skip("inline", "limit"),
                Err(reason) => record_skip("inline", reason),
            }
        }
    }
}
