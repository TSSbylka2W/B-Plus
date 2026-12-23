use crate::ir::MirFunction;
use crate::opt_hw_model::HwModel;
use crate::opt_loop::find_loops;
use crate::opt_multiversion_emit::apply_split;
use crate::opt_multiversion_shape::plan_loop;
use crate::opt_stream_fusion_ops::ValueFacts;
use crate::opt_telemetry::{record_applied, record_failure, record_run, record_skip};
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::HashMap;

const MAX_SPLITS: usize = 64;
const MAX_SPLIT_BLOCKS: usize = 256;
const MAX_SPLIT_INSTRS: usize = 4_000;

#[cfg(test)]
pub fn split_loops(function: &mut MirFunction, model: &HwModel) -> bool {
    split_loops_with_builtins(function, model, &HashMap::new())
}

pub fn split_loops_with_builtins(
    function: &mut MirFunction,
    model: &HwModel,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    record_run("multiversion");
    if !within_budget(function) {
        return false;
    }
    let width = model.register_block(1).clamp(2, 8);
    let mut changed = false;
    for _ in 0..MAX_SPLITS {
        if !split_once(function, width, builtins) {
            break;
        }
        changed = true;
        if !within_budget(function) {
            break;
        }
    }
    changed
}

fn within_budget(function: &MirFunction) -> bool {
    if function.blocks.len() > MAX_SPLIT_BLOCKS {
        return false;
    }
    let instrs: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    instrs <= MAX_SPLIT_INSTRS
}

fn split_once(
    function: &mut MirFunction,
    width: i64,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    let facts = ValueFacts::build(function);
    let loops = find_loops(function);
    if loops.is_empty() {
        return false;
    }
    let ranges = crate::opt_range::position_ranges(function);
    let mut plans = Vec::new();
    for item in &loops {
        match plan_loop(function, item, builtins, &facts, &ranges) {
            Ok(plan) => plans.push(plan),
            Err(reason) => record_skip("multiversion", reason),
        }
    }
    for plan in plans {
        let mut candidate = function.clone();
        match apply_split(&mut candidate, &plan, width) {
            Ok(()) => {
                if !verify_candidate(&candidate) {
                    record_failure("multiversion", "verify");
                    continue;
                }
                *function = candidate;
                record_applied("multiversion", 1);
                return true;
            }
            Err(reason) => record_skip("multiversion", reason),
        }
    }
    false
}

#[cfg(debug_assertions)]
fn verify_candidate(function: &MirFunction) -> bool {
    crate::verify::verify_one(function)
}

#[cfg(not(debug_assertions))]
fn verify_candidate(_function: &MirFunction) -> bool {
    true
}
