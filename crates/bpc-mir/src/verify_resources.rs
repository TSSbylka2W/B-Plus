use crate::ir::{MirFunction, MirInstr, MirProgram};
use crate::opt_dom::Dominators;
use crate::opt_roofline::{RooflineModel, RooflineReport, analyze_roofline};
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct AllocationInLoop {
    pub function: String,
    pub block: usize,
    pub loop_header: usize,
    pub callee: usize,
    pub builtin: String,
}

#[derive(Clone, Debug, Default)]
pub struct ResourceReport {
    pub allocations: usize,
    pub loop_allocations: usize,
    pub issues: Vec<AllocationInLoop>,
    pub roofline: Vec<RooflineReport>,
    pub issued_instructions: usize,
}

fn allocation_name(kind: BuiltinFunction) -> Option<&'static str> {
    match kind {
        BuiltinFunction::MemAlloc => Some("mem_alloc"),
        BuiltinFunction::ArenaAlloc => Some("arena_alloc"),
        BuiltinFunction::MemAllocZeroed => Some("mem_alloc_zeroed"),
        _ => None,
    }
}

fn successors(function: &MirFunction) -> Vec<Vec<usize>> {
    let mut result = vec![Vec::new(); function.blocks.len()];
    for (index, block) in function.blocks.iter().enumerate() {
        let Some(terminator) = block.terminator.as_ref() else {
            continue;
        };
        match terminator {
            crate::ir::MirTerminator::Goto(target) => {
                if let Some(row) = result.get_mut(index) {
                    row.push(target.index());
                }
            }
            crate::ir::MirTerminator::Branch {
                then_block,
                else_block,
                ..
            } => {
                if let Some(row) = result.get_mut(index) {
                    row.push(then_block.index());
                    row.push(else_block.index());
                }
            }
            _ => {}
        }
    }
    result
}

fn predecessors(succs: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut preds = vec![Vec::new(); succs.len()];
    for (source, targets) in succs.iter().enumerate() {
        for &target in targets {
            if let Some(row) = preds.get_mut(target) {
                row.push(source);
            }
        }
    }
    preds
}

fn natural_loop(header: usize, latch: usize, preds: &[Vec<usize>], blocks: usize) -> Vec<bool> {
    let mut in_loop = vec![false; blocks];
    if header >= blocks || latch >= blocks {
        return in_loop;
    }
    in_loop[header] = true;
    in_loop[latch] = true;
    let mut stack = vec![latch];
    while let Some(node) = stack.pop() {
        if node == header {
            continue;
        }
        if let Some(row) = preds.get(node) {
            for &pred in row {
                if pred < blocks && !in_loop[pred] {
                    in_loop[pred] = true;
                    stack.push(pred);
                }
            }
        }
    }
    in_loop
}

fn alloc_targets<S: BuildHasher>(
    function: &MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction, S>,
) -> HashMap<usize, (&'static str, FunctionId)> {
    let mut targets = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::FuncAddr { dest, function } = instr
                && let Some(kind) = builtins.get(function).copied().and_then(allocation_name)
            {
                targets.insert(dest.index(), (kind, *function));
            }
        }
    }
    targets
}

fn call_site(
    callee: usize,
    targets: &HashMap<usize, (&'static str, FunctionId)>,
) -> Option<&'static str> {
    targets.get(&callee).map(|entry| entry.0)
}

fn audit_function<S: BuildHasher>(
    function: &MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction, S>,
    report: &mut ResourceReport,
) {
    let targets = alloc_targets(function, builtins);
    if targets.is_empty() {
        return;
    }
    let blocks = function.blocks.len();
    let succs = successors(function);
    let preds = predecessors(&succs);
    let dominators = Dominators::compute(function);
    let mut loops: Vec<(usize, Vec<bool>)> = Vec::new();
    for source in 0..blocks {
        for target in succs.get(source).map_or(&[][..], Vec::as_slice) {
            if *target < blocks && dominators.dominates(*target, source) {
                let set = natural_loop(*target, source, &preds, blocks);
                loops.push((*target, set));
            }
        }
    }
    for (block_index, block) in function.blocks.iter().enumerate() {
        for instr in &block.instrs {
            if let MirInstr::FuncAddr { dest, .. } = instr
                && targets.contains_key(&dest.index())
            {
                report.allocations += 1;
            }
            let MirInstr::Call { callee, .. } = instr else {
                continue;
            };
            let Some(name) = call_site(callee.index(), &targets) else {
                continue;
            };
            report.issued_instructions = report.issued_instructions.saturating_add(1);
            let mut headers: Vec<usize> = loops
                .iter()
                .filter(|(_, set)| set.get(block_index).copied().unwrap_or(false))
                .map(|(header, _)| *header)
                .collect();
            headers.sort_unstable();
            headers.dedup();
            for header in headers {
                report.loop_allocations = report.loop_allocations.saturating_add(1);
                report.issues.push(AllocationInLoop {
                    function: function.name.clone(),
                    block: block_index,
                    loop_header: header,
                    callee: callee.index(),
                    builtin: name.to_owned(),
                });
            }
        }
    }
}

pub fn analyze_resources_function<S: BuildHasher>(
    function: &MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction, S>,
    model: &RooflineModel,
) -> ResourceReport {
    let mut report = ResourceReport {
        roofline: analyze_roofline(function, model),
        ..ResourceReport::default()
    };
    audit_function(function, builtins, &mut report);
    report.issues.sort();
    report.issues.dedup();
    report
}

pub fn audit_resources_program(program: &MirProgram) -> Vec<ResourceReport> {
    let builtins: HashMap<FunctionId, BuiltinFunction> = program.builtins.iter().copied().collect();
    let model = RooflineModel::detect();
    let mut reports = Vec::new();
    for function in &program.functions {
        if function.secret {
            continue;
        }
        let report = analyze_resources_function(function, &builtins, &model);
        if report.allocations > 0 || !report.roofline.is_empty() {
            reports.push(report);
        }
    }
    reports
}

pub fn allocation_free(report: &ResourceReport) -> bool {
    report.loop_allocations == 0 && report.issues.is_empty()
}

pub fn referenced_builtins(program: &MirProgram) -> HashSet<FunctionId> {
    let mut found = HashSet::new();
    for function in &program.functions {
        for block in &function.blocks {
            for instr in &block.instrs {
                if let MirInstr::FuncAddr { function, .. } = instr {
                    found.insert(*function);
                }
            }
        }
    }
    found
}
