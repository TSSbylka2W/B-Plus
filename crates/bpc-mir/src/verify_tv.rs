use crate::ir::{MirFunction, MirProgram, MirTerminator};
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::HashMap;

struct GridMismatch {
    location: Vec<u64>,
    before: u64,
    after: u64,
}

#[path = "verify_tv_corpus.rs"]
mod corpus_impl;
#[path = "verify_tv_grid.rs"]
mod grid_impl;
use corpus_impl::corpus;
#[path = "verify_tv_eval.rs"]
mod eval_impl;
use eval_impl::{evaluate, instruction_supported};

const MAX_PARAMS: usize = 2;
const MAX_BLOCKS: usize = 64;
const MAX_INSTRS: usize = 512;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TvMismatch {
    pub function: String,
    pub inputs: Vec<u64>,
    pub before: u64,
    pub after: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TranslationReport {
    pub checked: usize,
    pub proved: usize,
    pub mismatches: Vec<TvMismatch>,
}

impl TranslationReport {
    pub fn passed(&self) -> bool {
        self.mismatches.is_empty()
    }
}

pub fn evaluate_concrete(function: &MirFunction, inputs: &[u64]) -> Option<u64> {
    evaluate(function, inputs)
}

pub fn validate_translation(before: &MirProgram, after: &MirProgram) -> TranslationReport {
    let mut report = TranslationReport::default();
    let before_builtins = crate::gpu_call::builtin_map(before);
    let after_builtins = crate::gpu_call::builtin_map(after);
    for old in &before.functions {
        let Some(new) = after
            .functions
            .iter()
            .find(|function| function.id == old.id || function.name == old.name)
        else {
            continue;
        };
        if is_gpu_function(old, &before_builtins) || is_gpu_function(new, &after_builtins) {
            let expected = grid_impl::simulate(before, old);
            let actual = grid_impl::simulate(after, new);
            if let (Some(expected), Some(actual)) = (expected, actual) {
                report.checked = report.checked.saturating_add(1);
                if let Some(mismatch) = grid_impl::compare(&expected, &actual) {
                    report.mismatches.push(TvMismatch {
                        function: old.name.clone(),
                        inputs: mismatch.location,
                        before: mismatch.before,
                        after: mismatch.after,
                    });
                }
                continue;
            }
        }
        if !eligible(old) || !eligible(new) || old.params.len() != new.params.len() {
            continue;
        }
        report.checked = report.checked.saturating_add(1);
        check_function(old, new, &mut report);
    }
    report
}

fn is_gpu_function(
    function: &MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    if function.neuro_flags.gpu() {
        return true;
    }
    let refs = crate::gpu_call::function_refs(function);
    crate::gpu_uniform::has_gpu_builtin(function, &refs, builtins)
}

fn check_function(old: &MirFunction, new: &MirFunction, report: &mut TranslationReport) {
    match crate::verify_symbolic::prove_equivalent(old, new) {
        crate::verify_symbolic::SymbolicOutcome::Proved => {
            report.proved = report.proved.saturating_add(1);
            return;
        }
        crate::verify_symbolic::SymbolicOutcome::Counterexample(inputs) => {
            let expected = evaluate(old, &inputs);
            let actual = evaluate(new, &inputs);
            if let (Some(before), Some(after)) = (expected, actual)
                && before != after
            {
                report.mismatches.push(TvMismatch {
                    function: old.name.clone(),
                    inputs,
                    before,
                    after,
                });
                return;
            }
        }
        crate::verify_symbolic::SymbolicOutcome::Unknown => {}
    }
    check_corpus(old, new, report);
}

fn check_corpus(old: &MirFunction, new: &MirFunction, report: &mut TranslationReport) {
    for inputs in corpus(old) {
        let (Some(expected), Some(actual)) = (evaluate(old, &inputs), evaluate(new, &inputs))
        else {
            continue;
        };
        if expected != actual {
            report.mismatches.push(TvMismatch {
                function: old.name.clone(),
                inputs,
                before: expected,
                after: actual,
            });
            return;
        }
    }
}

fn instruction_count(function: &MirFunction) -> usize {
    function
        .blocks
        .iter()
        .map(|block| block.instrs.len())
        .sum()
}

fn eligible(function: &MirFunction) -> bool {
    if function.sret.is_some()
        || function.params.len() > MAX_PARAMS
        || function.blocks.is_empty()
        || function.blocks.len() > MAX_BLOCKS
        || function.entry.index() >= function.blocks.len()
        || instruction_count(function) > MAX_INSTRS
    {
        return false;
    }
    let mut has_value_return = false;
    for block in &function.blocks {
        let Some(terminator) = block.terminator.as_ref() else {
            return false;
        };
        match terminator {
            MirTerminator::Goto(target) => {
                if target.index() >= function.blocks.len() {
                    return false;
                }
            }
            MirTerminator::Branch {
                then_block,
                else_block,
                ..
            } => {
                if then_block.index() >= function.blocks.len()
                    || else_block.index() >= function.blocks.len()
                {
                    return false;
                }
            }
            MirTerminator::Return(Some(_)) => has_value_return = true,
            MirTerminator::Return(None) | MirTerminator::Unreachable => {}
        }
        if !block
            .instrs
            .iter()
            .all(|instr| instruction_supported(function, instr))
        {
            return false;
        }
    }
    has_value_return
}
