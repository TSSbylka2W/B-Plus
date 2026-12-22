use crate::ir::{MirFunction, MirInstr, MirProgram, MirTerminator};
use crate::opt_range::{CallContext, MAX_VALUE, MIN_VALUE, Range, get, position_ranges_with};
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::{HashMap, HashSet};

const MAX_ROUNDS: usize = 16;

pub fn infer_return_ranges(program: &mut MirProgram) {
    let builtins: HashMap<FunctionId, BuiltinFunction> = program.builtins.iter().copied().collect();
    let user_ids: HashSet<FunctionId> = program.functions.iter().map(|item| item.id).collect();
    let escaped = escaped_functions(program, &user_ids);
    let original_params: Vec<Vec<Option<(i64, i64)>>> = program
        .functions
        .iter()
        .map(|function| function.param_ranges.clone())
        .collect();
    let original_returns: Vec<Option<(i64, i64)>> = program
        .functions
        .iter()
        .map(|function| function.return_range)
        .collect();
    let mut converged = false;
    for _ in 0..MAX_ROUNDS {
        let params_changed = propagate_param_ranges(program, &builtins, &escaped, &user_ids);
        let returns_changed = propagate_return_ranges(program, &builtins);
        if !params_changed && !returns_changed {
            converged = true;
            break;
        }
    }
    if !converged {
        for (function, params) in program.functions.iter_mut().zip(original_params) {
            function.param_ranges = params;
        }
        for (function, range) in program.functions.iter_mut().zip(original_returns) {
            function.return_range = range;
        }
    }
}

fn propagate_param_ranges(
    program: &mut MirProgram,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    escaped: &HashSet<FunctionId>,
    user_ids: &HashSet<FunctionId>,
) -> bool {
    let returns = collect_returns(program);
    let arities: HashMap<FunctionId, usize> = program
        .functions
        .iter()
        .map(|function| (function.id, function.params.len()))
        .collect();
    let mut incoming: HashMap<FunctionId, Vec<Option<Range>>> = HashMap::new();
    for function in &program.functions {
        if function.secret {
            continue;
        }
        let callees = crate::opt_inline::resolve_functions(function);
        let context = CallContext {
            callees: &callees,
            returns: &returns,
            builtins,
        };
        let states = position_ranges_with(function, Some(&context));
        for (block_index, block) in function.blocks.iter().enumerate() {
            for (position, instr) in block.instrs.iter().enumerate() {
                let MirInstr::Call { callee, args, .. } = instr else {
                    continue;
                };
                let Some(id) = callees.get(callee).copied() else {
                    continue;
                };
                if !user_ids.contains(&id) || escaped.contains(&id) {
                    continue;
                }
                let Some(arity) = arities.get(&id).copied() else {
                    continue;
                };
                if args.len() != arity {
                    continue;
                }
                let Some(row) = states
                    .get(block_index)
                    .and_then(|block| block.get(position))
                else {
                    continue;
                };
                for (index, arg) in args.iter().enumerate() {
                    let range = get(row, *arg);
                    if range == Range::top() {
                        continue;
                    }
                    let entry = incoming.entry(id).or_insert_with(|| vec![None; arity]);
                    let existing = entry[index];
                    entry[index] = Some(existing.map_or(range, |current| current.union(range)));
                }
            }
        }
    }
    let mut changed = false;
    for function in &mut program.functions {
        if function.secret || escaped.contains(&function.id) {
            continue;
        }
        let Some(values) = incoming.get(&function.id) else {
            continue;
        };
        for (slot, value) in function.param_ranges.iter_mut().zip(values.iter()) {
            let merged = match (*slot, *value) {
                (Some((lo, hi)), Some(range)) => Some((lo.min(range.lo), hi.max(range.hi))),
                (Some(current), None) => Some(current),
                (None, Some(range)) => Some((range.lo, range.hi)),
                (None, None) => None,
            };
            if *slot != merged {
                *slot = merged;
                changed = true;
            }
        }
    }
    changed
}

fn propagate_return_ranges(
    program: &mut MirProgram,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    let returns = collect_returns(program);
    let computed: Vec<Option<(i64, i64)>> = program
        .functions
        .iter()
        .map(|function| {
            if function.secret {
                None
            } else {
                compute_return_range(function, builtins, &returns)
            }
        })
        .collect();
    let mut changed = false;
    for (function, value) in program.functions.iter_mut().zip(computed) {
        let merged = if function.secret {
            function.return_range
        } else {
            match (function.return_range, value) {
                (Some(current), Some(next)) => {
                    let lo = current.0.max(next.0);
                    let hi = current.1.min(next.1);
                    if lo <= hi {
                        Some((lo, hi))
                    } else {
                        Some(current)
                    }
                }
                (Some(current), None) => Some(current),
                (None, Some(next)) => Some(next),
                (None, None) => None,
            }
        };
        if function.return_range != merged {
            function.return_range = merged;
            changed = true;
        }
    }
    changed
}

fn collect_returns(program: &MirProgram) -> HashMap<FunctionId, (i64, i64)> {
    program
        .functions
        .iter()
        .filter(|function| !function.secret)
        .filter_map(|function| function.return_range.map(|range| (function.id, range)))
        .collect()
}

fn compute_return_range(
    function: &MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    returns: &HashMap<FunctionId, (i64, i64)>,
) -> Option<(i64, i64)> {
    let callees = crate::opt_inline::resolve_functions(function);
    let context = CallContext {
        callees: &callees,
        returns,
        builtins,
    };
    let states = crate::opt_bce::range_states_with(function, Some(&context));
    let mut total: Option<Range> = None;
    for (index, block) in function.blocks.iter().enumerate() {
        let Some(MirTerminator::Return(Some(value))) = &block.terminator else {
            continue;
        };
        let Some(state) = states.get(index).and_then(Option::as_ref) else {
            continue;
        };
        let range = get(state, *value);
        total = Some(total.map_or(range, |current| current.union(range)));
    }
    let range = total?;
    if range.lo == MIN_VALUE && range.hi == MAX_VALUE {
        return None;
    }
    Some((range.lo, range.hi))
}

fn escaped_functions(program: &MirProgram, user_ids: &HashSet<FunctionId>) -> HashSet<FunctionId> {
    let mut escaped = HashSet::new();
    let mut unknown_call = false;
    for function in &program.functions {
        let resolved = crate::opt_inline::resolve_functions(function);
        for block in &function.blocks {
            for instr in &block.instrs {
                if let MirInstr::Call { callee, args, .. } = instr {
                    for arg in args {
                        if let Some(target) = resolved.get(arg).copied() {
                            escaped.insert(target);
                        }
                    }
                    if !resolved.contains_key(callee) {
                        unknown_call = true;
                    }
                }
                if let MirInstr::Copy { dest, source } = instr
                    && let Some(id) = resolved.get(source).copied()
                    && !resolved.contains_key(dest)
                {
                    escaped.insert(id);
                }
                for reg in instruction_value_regs(instr) {
                    if let Some(id) = resolved.get(&reg).copied() {
                        escaped.insert(id);
                    }
                }
            }
            if let Some(MirTerminator::Return(Some(value))) = &block.terminator
                && let Some(id) = resolved.get(value).copied()
            {
                escaped.insert(id);
            }
        }
        for instr in function.blocks.iter().flat_map(|block| block.instrs.iter()) {
            if let MirInstr::FuncAddr { .. } | MirInstr::Call { .. } | MirInstr::Copy { .. } = instr
            {
                continue;
            }
            for reg in all_regs(instr) {
                if let Some(id) = resolved.get(&reg).copied() {
                    escaped.insert(id);
                }
            }
        }
    }
    if unknown_call {
        return user_ids.clone();
    }
    escaped
}

fn instruction_value_regs(instr: &MirInstr) -> Vec<crate::ids::MirVReg> {
    match instr {
        MirInstr::Store { value, .. } | MirInstr::StoreBe { value, .. } => vec![*value],
        MirInstr::MemCopy { source, .. } => vec![*source],
        _ => Vec::new(),
    }
}

fn all_regs(instr: &MirInstr) -> Vec<crate::ids::MirVReg> {
    let mut regs = Vec::new();
    match instr {
        MirInstr::Binary { left, right, .. }
        | MirInstr::VectorBinary { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. } => regs.extend([*left, *right]),
        MirInstr::Unary { operand, .. }
        | MirInstr::Cast { operand, .. }
        | MirInstr::VectorUnary { operand, .. } => regs.push(*operand),
        MirInstr::Offset { base, .. } => regs.push(*base),
        MirInstr::Index { base, index, .. } => regs.extend([*base, *index]),
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            regs.extend([*address, *value]);
        }
        MirInstr::Load { address, .. }
        | MirInstr::LoadBe { address, .. }
        | MirInstr::Zero { address, .. }
        | MirInstr::Prefetch { address, .. } => regs.push(*address),
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => regs.extend([*condition, *then_value, *else_value]),
        MirInstr::MemCopy { dest, source, .. } => regs.extend([*dest, *source]),
        MirInstr::BoundsCheck { index, length } => regs.extend([*index, *length]),
        MirInstr::ScanEq { source, byte, .. } => regs.extend([*source, *byte]),
        MirInstr::ShuffleLut { data, table, .. } => regs.extend([*data, *table]),
        MirInstr::Call { args, .. } => regs.extend(args.iter().copied()),
        MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. }
        | MirInstr::Const { .. }
        | MirInstr::Copy { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. } => {}
    }
    regs
}
