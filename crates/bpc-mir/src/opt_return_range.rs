use crate::ids::MirVReg;
use crate::ir::{MirBlock, MirInstr, MirProgram, MirTerminator};
use crate::opt_range::{CallContext, MAX_VALUE, MIN_VALUE, Range, get, transfer_instr_with};
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::{HashMap, HashSet, VecDeque};

mod escape;
use escape::escaped_functions;

const MAX_ROUNDS: usize = 16;

pub struct FunctionAnalysis {
    contributions: HashMap<usize, Vec<Option<Range>>>,
    returns: Option<(i64, i64)>,
}

struct InferenceSetup {
    builtins: HashMap<FunctionId, BuiltinFunction>,
    original_params: Vec<Vec<Option<(i64, i64)>>>,
    original_returns: Vec<Option<(i64, i64)>>,
    index_of: HashMap<FunctionId, usize>,
    eligible: Vec<bool>,
    callees_all: Vec<HashMap<MirVReg, FunctionId>>,
    callers_of: Vec<Vec<usize>>,
    needs_flow: Vec<bool>,
    returns: HashMap<FunctionId, (i64, i64)>,
    non_secret: usize,
}

pub struct FlowContext<'a> {
    callees: &'a HashMap<MirVReg, FunctionId>,
    returns: &'a HashMap<FunctionId, (i64, i64)>,
    builtins: &'a HashMap<FunctionId, BuiltinFunction>,
    index_of: &'a HashMap<FunctionId, usize>,
    eligible: &'a [bool],
}

fn prepare_inference(program: &MirProgram) -> InferenceSetup {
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
    let count = program.functions.len();
    let index_of: HashMap<FunctionId, usize> = program
        .functions
        .iter()
        .enumerate()
        .map(|(index, function)| (function.id, index))
        .collect();
    let eligible: Vec<bool> = program
        .functions
        .iter()
        .map(|function| !function.secret && !escaped.contains(&function.id))
        .collect();
    let callees_all: Vec<HashMap<_, FunctionId>> = program
        .functions
        .iter()
        .map(crate::opt_inline::resolve_functions)
        .collect();
    let mut callers_of: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (caller, callees) in callees_all.iter().enumerate() {
        if program
            .functions
            .get(caller)
            .is_none_or(|function| function.secret)
        {
            continue;
        }
        let mut seen: HashSet<usize> = HashSet::new();
        for id in callees.values() {
            if let Some(&target) = index_of.get(id)
                && seen.insert(target)
            {
                callers_of[target].push(caller);
            }
        }
    }
    let needs_flow: Vec<bool> = (0..count)
        .map(|index| function_has_target(program, index, &callees_all[index], &index_of, &eligible))
        .collect();
    let returns = collect_returns(program);
    let non_secret = program
        .functions
        .iter()
        .filter(|function| !function.secret)
        .count();
    InferenceSetup {
        builtins,
        original_params,
        original_returns,
        index_of,
        eligible,
        callees_all,
        callers_of,
        needs_flow,
        returns,
        non_secret,
    }
}

pub fn infer_return_ranges(program: &mut MirProgram) {
    let timer = std::time::Instant::now();
    let mut setup = prepare_inference(program);
    let count = program.functions.len();
    let mut contributions: Vec<HashMap<usize, Vec<Option<Range>>>> = vec![HashMap::new(); count];
    let mut queued = vec![false; count];
    let mut queue = VecDeque::new();
    for (index, function) in program.functions.iter().enumerate() {
        if !function.secret {
            queued[index] = true;
            queue.push_back(index);
        }
    }
    let non_secret = setup.non_secret;
    let budget = non_secret
        .saturating_mul(MAX_ROUNDS)
        .saturating_mul(2)
        .max(1);
    let mut pops = 0_usize;
    let mut param_changes = 0_usize;
    let mut return_changes = 0_usize;
    let mut converged = true;
    while let Some(index) = queue.pop_front() {
        queued[index] = false;
        pops += 1;
        if pops > budget {
            converged = false;
            break;
        }
        let analyze_start = std::time::Instant::now();
        let context = FlowContext {
            callees: &setup.callees_all[index],
            returns: &setup.returns,
            builtins: &setup.builtins,
            index_of: &setup.index_of,
            eligible: &setup.eligible,
        };
        let analysis = analyze_function(program, index, &context, setup.needs_flow[index]);
        let analyze_ms = analyze_start.elapsed().as_secs_f64() * 1000.0;
        if analyze_ms >= 0.4 && std::env::var_os("BPC_PROFILE_RR").is_some() {
            eprintln!(
                "RR fn {}: {analyze_ms:.3} ms",
                program.functions[index].name
            );
        }
        if std::env::var_os("BPC_PROFILE_RR_DETAIL").is_some() {
            eprintln!(
                "RR detail {}: targets={} ret={:?}",
                program.functions[index].name,
                analysis.contributions.len(),
                analysis.returns
            );
        }
        let old_contributions =
            std::mem::replace(&mut contributions[index], analysis.contributions);
        let mut touched: Vec<usize> = Vec::new();
        for (&target, values) in &contributions[index] {
            if old_contributions.get(&target) != Some(values) {
                touched.push(target);
            }
        }
        for (&target, values) in &old_contributions {
            if !contributions[index].contains_key(&target) && !values.is_empty() {
                touched.push(target);
            }
        }
        for target in touched {
            if apply_incoming(program, target, &contributions, &setup.original_params) {
                param_changes += 1;
                enqueue(&mut queue, &mut queued, target);
            }
        }
        let id = program.functions[index].id;
        let current = program.functions[index].return_range;
        let merged = merge_return_range(current, analysis.returns);
        if merged != current {
            return_changes += 1;
            program.functions[index].return_range = merged;
            if let Some(range) = merged {
                setup.returns.insert(id, range);
            } else {
                setup.returns.remove(&id);
            }
            for &caller in &setup.callers_of[index] {
                enqueue(&mut queue, &mut queued, caller);
            }
        }
    }
    let tainted = secret_tainted(program, &setup);
    rollback_inference(program, &setup, tainted, converged);
    if std::env::var_os("BPC_PROFILE_RR").is_some() {
        eprintln!(
            "RR total: {:.3} ms pops={pops} params={param_changes} returns={return_changes} n={non_secret} converged={converged}",
            timer.elapsed().as_secs_f64() * 1000.0
        );
    }
}

fn secret_tainted(program: &MirProgram, setup: &InferenceSetup) -> HashSet<usize> {
    let mut tainted: HashSet<usize> = HashSet::new();
    for (index, function) in program.functions.iter().enumerate() {
        if !function.secret {
            continue;
        }
        for id in setup.callees_all[index].values() {
            if let Some(&target) = setup.index_of.get(id)
                && setup.eligible.get(target).copied() == Some(true)
            {
                tainted.insert(target);
            }
        }
    }
    tainted
}

fn rollback_inference(
    program: &mut MirProgram,
    setup: &InferenceSetup,
    tainted: HashSet<usize>,
    converged: bool,
) {
    for target in tainted {
        if let Some(function) = program.functions.get_mut(target)
            && let Some(original) = setup.original_params.get(target)
        {
            function.param_ranges.clone_from(original);
        }
    }
    if !converged {
        for (function, params) in program.functions.iter_mut().zip(&setup.original_params) {
            function.param_ranges.clone_from(params);
        }
        for (function, range) in program.functions.iter_mut().zip(&setup.original_returns) {
            function.return_range = *range;
        }
    }
}

fn enqueue(queue: &mut VecDeque<usize>, queued: &mut [bool], index: usize) {
    if let Some(mark) = queued.get_mut(index)
        && !*mark
    {
        *mark = true;
        queue.push_back(index);
    }
}

fn merge_return_range(
    current: Option<(i64, i64)>,
    value: Option<(i64, i64)>,
) -> Option<(i64, i64)> {
    match (current, value) {
        (Some(current), Some(next)) => {
            let lo = current.0.min(next.0);
            let hi = current.1.max(next.1);
            if lo == MIN_VALUE && hi == MAX_VALUE {
                None
            } else {
                Some((lo, hi))
            }
        }
        (_, None) => None,
        (None, Some(next)) => Some(next),
    }
}
mod opt_return_range_part1;
pub use self::opt_return_range_part1::*;
