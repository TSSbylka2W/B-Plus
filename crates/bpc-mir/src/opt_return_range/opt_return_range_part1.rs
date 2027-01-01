use super::{
    CallContext, FlowContext, FunctionAnalysis, FunctionId, HashMap, MAX_VALUE, MIN_VALUE,
    MirBlock, MirInstr, MirProgram, MirTerminator, MirVReg, Range, get, transfer_instr_with,
};
pub fn function_has_target(
    program: &MirProgram,
    index: usize,
    callees: &HashMap<MirVReg, FunctionId>,
    index_of: &HashMap<FunctionId, usize>,
    eligible: &[bool],
) -> bool {
    let Some(function) = program.functions.get(index) else {
        return false;
    };
    for block in &function.blocks {
        for instr in &block.instrs {
            let MirInstr::Call { callee, args, .. } = instr else {
                continue;
            };
            if let Some(id) = callees.get(callee).copied()
                && let Some(&target) = index_of.get(&id)
                && eligible.get(target).copied() == Some(true)
                && program
                    .functions
                    .get(target)
                    .is_some_and(|item| item.params.len() == args.len())
            {
                return true;
            }
        }
    }
    false
}

pub fn local_return_candidate(function: &crate::ir::MirFunction) -> Option<(i64, i64)> {
    let entry = function.entry.index();
    if entry >= function.blocks.len() {
        return None;
    }
    let mut return_value = None;
    for (index, block) in function.blocks.iter().enumerate() {
        let Some(MirTerminator::Return(Some(value))) = &block.terminator else {
            continue;
        };
        if index != entry {
            return None;
        }
        return_value = Some(*value);
    }
    let value = return_value?;
    let state = crate::opt_range::entry_state(function);
    let range = get(&state, value);
    if range.lo == MIN_VALUE && range.hi == MAX_VALUE {
        None
    } else {
        Some((range.lo, range.hi))
    }
}

pub fn analyze_function(
    program: &MirProgram,
    index: usize,
    context: &FlowContext<'_>,
    needs_flow: bool,
) -> FunctionAnalysis {
    let callees = context.callees;
    let returns = context.returns;
    let builtins = context.builtins;
    let index_of = context.index_of;
    let eligible = context.eligible;
    let Some(function) = program.functions.get(index) else {
        return FunctionAnalysis {
            contributions: HashMap::new(),
            returns: None,
        };
    };
    if !needs_flow {
        return FunctionAnalysis {
            contributions: HashMap::new(),
            returns: local_return_candidate(function),
        };
    }
    let context = CallContext {
        callees,
        returns,
        builtins,
    };
    let flow = FlowContext {
        callees,
        returns,
        builtins,
        index_of,
        eligible,
    };
    let states = crate::opt_bce::range_states_with(function, Some(&context));
    let mut contributions: HashMap<usize, Vec<Option<Range>>> = HashMap::new();
    for (block_index, block) in function.blocks.iter().enumerate() {
        let Some(mut state) = states.get(block_index).cloned().flatten() else {
            record_unknown_calls(program, block, &flow, &mut contributions);
            continue;
        };
        for instr in &block.instrs {
            if let MirInstr::Call { callee, args, .. } = instr {
                record_call_args(program, *callee, args, &state, &flow, &mut contributions);
            }
            transfer_instr_with(instr, &mut state, Some(&context));
        }
    }
    let mut total: Option<Range> = None;
    for (block_index, block) in function.blocks.iter().enumerate() {
        let Some(MirTerminator::Return(Some(value))) = &block.terminator else {
            continue;
        };
        let Some(state) = states.get(block_index).and_then(Option::as_ref) else {
            continue;
        };
        let range = get(state, *value);
        total = Some(total.map_or(range, |current| current.union(range)));
    }
    let returns = total.and_then(|range| {
        if range.lo == MIN_VALUE && range.hi == MAX_VALUE {
            None
        } else {
            Some((range.lo, range.hi))
        }
    });
    FunctionAnalysis {
        contributions,
        returns,
    }
}

pub fn record_call_args(
    program: &MirProgram,
    callee: MirVReg,
    args: &[MirVReg],
    state: &[Range],
    flow: &FlowContext<'_>,
    contributions: &mut HashMap<usize, Vec<Option<Range>>>,
) {
    let Some(id) = flow.callees.get(&callee).copied() else {
        return;
    };
    let Some(&target) = flow.index_of.get(&id) else {
        return;
    };
    if flow.eligible.get(target).copied() != Some(true) {
        return;
    }
    let arity = program
        .functions
        .get(target)
        .map_or(0, |item| item.params.len());
    if args.len() != arity {
        return;
    }
    let entry = contributions
        .entry(target)
        .or_insert_with(|| vec![None; arity]);
    for (position, arg) in args.iter().enumerate() {
        let range = get(state, *arg);
        let existing = entry[position];
        entry[position] = Some(existing.map_or(range, |current| current.union(range)));
    }
}

pub fn record_unknown_calls(
    program: &MirProgram,
    block: &MirBlock,
    flow: &FlowContext<'_>,
    contributions: &mut HashMap<usize, Vec<Option<Range>>>,
) {
    for instr in &block.instrs {
        let MirInstr::Call { callee, args, .. } = instr else {
            continue;
        };
        let Some(id) = flow.callees.get(callee).copied() else {
            continue;
        };
        let Some(&target) = flow.index_of.get(&id) else {
            continue;
        };
        if flow.eligible.get(target).copied() != Some(true) {
            continue;
        }
        let arity = program
            .functions
            .get(target)
            .map_or(0, |item| item.params.len());
        if args.len() != arity {
            continue;
        }
        let entry = contributions
            .entry(target)
            .or_insert_with(|| vec![None; arity]);
        for slot in entry.iter_mut() {
            *slot = Some(Range::top());
        }
    }
}

pub fn apply_incoming(
    program: &mut MirProgram,
    target: usize,
    contributions: &[HashMap<usize, Vec<Option<Range>>>],
    original_params: &[Vec<Option<(i64, i64)>>],
) -> bool {
    let Some(function) = program.functions.get_mut(target) else {
        return false;
    };
    let arity = function.params.len();
    let mut aggregate: Vec<Option<Range>> = vec![None; arity];
    for caller in contributions {
        let Some(values) = caller.get(&target) else {
            continue;
        };
        for (slot, value) in aggregate.iter_mut().zip(values.iter()) {
            if let Some(range) = value {
                *slot = Some(slot.map_or(*range, |current| current.union(*range)));
            }
        }
    }
    let original = original_params.get(target);
    let mut changed = false;
    for (index, slot) in function.param_ranges.iter_mut().enumerate() {
        let hint = original
            .and_then(|values| values.get(index))
            .copied()
            .flatten();
        let candidate = aggregate.get(index).copied().flatten();
        let merged = match candidate {
            Some(range) if range.lo == MIN_VALUE && range.hi == MAX_VALUE => hint,
            Some(range) => match *slot {
                Some((lo, hi)) => Some((lo.min(range.lo), hi.max(range.hi))),
                None => Some((range.lo, range.hi)),
            },
            None => hint,
        };
        if *slot != merged {
            *slot = merged;
            changed = true;
        }
    }
    changed
}

pub fn collect_returns(program: &MirProgram) -> HashMap<FunctionId, (i64, i64)> {
    program
        .functions
        .iter()
        .filter(|function| !function.secret)
        .filter_map(|function| function.return_range.map(|range| (function.id, range)))
        .collect()
}
