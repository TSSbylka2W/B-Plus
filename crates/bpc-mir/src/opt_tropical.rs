use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt_inline::resolve_functions;
use crate::opt_stream_fusion_ops::ValueFacts;
use crate::opt_tropical_select::{compare_defs, select_tropical};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;

const MAX_INSTRS: usize = 40_000;
const MAX_VREGS: usize = 8_000;
const MAX_REWRITES: usize = 8;
const MAX_BLOCK_INSTRS: usize = 2_048;

#[derive(Clone, Copy)]
struct TropicalNode {
    is_min: bool,
    args: [MirVReg; 2],
}

enum Rewrite {
    Copy(MirVReg),
    Const(u64),
}

pub fn reduce_tropical(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) {
    let total: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    if total > MAX_INSTRS || function.vregs.len() > MAX_VREGS {
        return;
    }
    for _ in 0..MAX_REWRITES {
        if !rewrite_once(function, builtins) {
            break;
        }
    }
}

fn definition_counts(function: &MirFunction) -> Vec<u32> {
    let mut counts = vec![0_u32; function.vregs.len()];
    for param in &function.params {
        if let Some(slot) = counts.get_mut(param.index()) {
            *slot = slot.saturating_add(1);
        }
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr)
                && let Some(slot) = counts.get_mut(dest.index())
            {
                *slot = slot.saturating_add(1);
            }
        }
    }
    counts
}

fn single(slot: &[u32], reg: MirVReg) -> bool {
    slot.get(reg.index()).copied() == Some(1)
}

fn tropical_kind(
    mapped: Option<FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> Option<bool> {
    match mapped.and_then(|id| builtins.get(&id).copied()) {
        Some(BuiltinFunction::MinI64) => Some(true),
        Some(BuiltinFunction::MaxI64) => Some(false),
        _ => None,
    }
}

fn same_key(left: MirVReg, right: MirVReg, facts: &ValueFacts) -> bool {
    facts.key(left) == facts.key(right)
}

fn absorption(
    args: [MirVReg; 2],
    is_min: bool,
    nodes: &HashMap<MirVReg, TropicalNode>,
    facts: &ValueFacts,
) -> Option<MirVReg> {
    for index in 0..2 {
        let candidate = args[index];
        let other = args[1 - index];
        let Some(node) = nodes.get(&candidate) else {
            continue;
        };
        if node.is_min == is_min {
            continue;
        }
        if same_key(node.args[0], other, facts) || same_key(node.args[1], other, facts) {
            return Some(other);
        }
    }
    None
}

fn duplicate(
    args: [MirVReg; 2],
    is_min: bool,
    seen: &[(bool, MirVReg, MirVReg, MirVReg)],
    facts: &ValueFacts,
) -> Option<MirVReg> {
    for (seen_min, left, right, dest) in seen {
        if *seen_min != is_min {
            continue;
        }
        let same_order = same_key(*left, args[0], facts) && same_key(*right, args[1], facts);
        let swapped = same_key(*left, args[1], facts) && same_key(*right, args[0], facts);
        if same_order || swapped {
            return Some(*dest);
        }
    }
    None
}

fn constant_fold(args: [MirVReg; 2], is_min: bool, facts: &ValueFacts) -> Option<u64> {
    let a = facts.constant(args[0])?.cast_signed();
    let b = facts.constant(args[1])?.cast_signed();
    let value = if is_min { a.min(b) } else { a.max(b) };
    Some(value.cast_unsigned())
}

fn simplify_call(
    args: [MirVReg; 2],
    is_min: bool,
    nodes: &HashMap<MirVReg, TropicalNode>,
    seen: &[(bool, MirVReg, MirVReg, MirVReg)],
    facts: &ValueFacts,
) -> Option<Rewrite> {
    if let Some(bits) = constant_fold(args, is_min, facts) {
        return Some(Rewrite::Const(bits));
    }
    if same_key(args[0], args[1], facts) {
        return Some(Rewrite::Copy(args[0]));
    }
    if let Some(source) = absorption(args, is_min, nodes, facts) {
        return Some(Rewrite::Copy(source));
    }
    if let Some(source) = duplicate(args, is_min, seen, facts) {
        return Some(Rewrite::Copy(source));
    }
    None
}

fn i64_ty(function: &MirFunction, reg: MirVReg) -> bool {
    function
        .vregs
        .get(reg.index())
        .is_some_and(|info| info.ty == Ty::Int(IntKind::I64))
}

fn is_sync_builtin(builtin: BuiltinFunction) -> bool {
    matches!(
        builtin,
        BuiltinFunction::AtomicLoad
            | BuiltinFunction::AtomicStore
            | BuiltinFunction::AtomicAdd
            | BuiltinFunction::AtomicCas
            | BuiltinFunction::AtomicFence
            | BuiltinFunction::CpuPause
            | BuiltinFunction::MutexLock
            | BuiltinFunction::MutexUnlock
            | BuiltinFunction::FutexWait
            | BuiltinFunction::FutexWake
    )
}

fn block_has_sync(
    block: &crate::ir::MirBlock,
    resolved: &HashMap<MirVReg, FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    block.instrs.iter().any(|instr| {
        let MirInstr::Call { callee, .. } = instr else {
            return false;
        };
        resolved
            .get(callee)
            .and_then(|id| builtins.get(id))
            .is_some_and(|builtin| is_sync_builtin(*builtin))
    })
}

fn apply_rewrite(instr: &mut MirInstr, dest: MirVReg, rewrite: &Rewrite) -> bool {
    *instr = match *rewrite {
        Rewrite::Copy(source) => MirInstr::Copy { dest, source },
        Rewrite::Const(value) => MirInstr::Const {
            dest,
            value: MirConst::Int(value),
        },
    };
    true
}

fn rewrite_once(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    let defs = definition_counts(function);
    let facts = ValueFacts::build(function);
    let compares = compare_defs(function, &defs);
    let resolved = resolve_functions(function);
    for block_index in 0..function.blocks.len() {
        let Some(block) = function.blocks.get(block_index) else {
            continue;
        };
        if block.instrs.len() > MAX_BLOCK_INSTRS || block_has_sync(block, &resolved, builtins) {
            continue;
        }
        let mut nodes: HashMap<MirVReg, TropicalNode> = HashMap::new();
        let mut seen: Vec<(bool, MirVReg, MirVReg, MirVReg)> = Vec::new();
        for position in 0..block.instrs.len() {
            let Some(instr) = block.instrs.get(position).cloned() else {
                continue;
            };
            let tropical = match &instr {
                MirInstr::Call {
                    dest: Some(dest),
                    callee,
                    args,
                    sret: None,
                } if args.len() == 2 => {
                    let Some(is_min) = tropical_kind(resolved.get(callee).copied(), builtins)
                    else {
                        continue;
                    };
                    let pair = [args[0], args[1]];
                    if !single(&defs, *dest)
                        || !single(&defs, pair[0])
                        || !single(&defs, pair[1])
                        || !single(&defs, *callee)
                        || !i64_ty(function, *dest)
                        || !i64_ty(function, pair[0])
                        || !i64_ty(function, pair[1])
                    {
                        continue;
                    }
                    (*dest, is_min, pair)
                }
                MirInstr::Select { dest, .. } => {
                    let Some((is_min, pair)) = select_tropical(function, &instr, &compares, &facts)
                    else {
                        continue;
                    };
                    if !single(&defs, *dest) || !single(&defs, pair[0]) || !single(&defs, pair[1]) {
                        continue;
                    }
                    (*dest, is_min, pair)
                }
                _ => continue,
            };
            let (dest, is_min, pair) = tropical;
            if let Some(rewrite) = simplify_call(pair, is_min, &nodes, &seen, &facts) {
                if let Some(block) = function.blocks.get_mut(block_index)
                    && let Some(target) = block.instrs.get_mut(position)
                {
                    return apply_rewrite(target, dest, &rewrite);
                }
                return false;
            }
            nodes.insert(dest, TropicalNode { is_min, args: pair });
            seen.push((is_min, pair[0], pair[1], dest));
        }
    }
    false
}
