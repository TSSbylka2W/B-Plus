use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirProgram};
use crate::opt::defined_vreg;
use crate::opt_string_cfg::{collect_instr_uses, successors, term_uses};
use crate::verify_bits::BitMask256;

const MASK_LIMIT: usize = 256;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct UseBeforeDef {
    pub function: String,
    pub block: usize,
    pub vreg: usize,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct TaintSink {
    pub function: String,
    pub block: usize,
    pub callee: usize,
    pub secret_args: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct TaintReport {
    pub uninitialized: Vec<UseBeforeDef>,
    pub sinks: Vec<TaintSink>,
    pub defined_in: Vec<BitMask256>,
    pub tainted_out: Vec<BitMask256>,
    pub complete: bool,
}

fn source_mask(function: &MirFunction) -> BitMask256 {
    let mut mask = BitMask256::empty();
    for reg in function.params.iter().chain(function.sret.as_ref()) {
        mask.insert(reg.index());
    }
    mask
}

fn block_use_def(function: &MirFunction, block: usize) -> (BitMask256, BitMask256, bool) {
    let mut uses = BitMask256::empty();
    let mut defs = BitMask256::empty();
    let mut collected = Vec::new();
    let mut complete = true;
    if let Some(item) = function.blocks.get(block) {
        for instr in &item.instrs {
            collected.clear();
            collect_instr_uses(instr, &mut collected);
            for reg in &collected {
                register(&mut uses, *reg, &defs, &mut complete);
            }
            if let Some(dest) = defined_vreg(instr) {
                complete &= defs.insert(dest.index());
            }
        }
        for reg in term_uses(item.terminator.as_ref()) {
            register(&mut uses, reg, &defs, &mut complete);
        }
    }
    (uses, defs, complete)
}

fn register(uses: &mut BitMask256, reg: MirVReg, defs: &BitMask256, complete: &mut bool) {
    let index = reg.index();
    if index >= MASK_LIMIT {
        *complete = false;
    } else if !defs.contains(index) {
        uses.insert(index);
    }
}

fn reachable_blocks(succs: &[Vec<usize>], entry: usize) -> Vec<bool> {
    let mut reachable = vec![false; succs.len()];
    let mut stack = vec![entry];
    while let Some(block) = stack.pop() {
        let Some(flag) = reachable.get_mut(block) else {
            continue;
        };
        if *flag {
            continue;
        }
        *flag = true;
        if let Some(targets) = succs.get(block) {
            stack.extend(targets.iter().copied());
        }
    }
    reachable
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

fn solve_definite(function: &MirFunction, report: &mut TaintReport) {
    let blocks = function.blocks.len();
    let entry = function.entry.index();
    if blocks == 0 || entry >= blocks {
        return;
    }
    let succs = successors(function);
    let preds = predecessors(&succs);
    let reachable = reachable_blocks(&succs, entry);
    let mut block_defs = Vec::with_capacity(blocks);
    for block in 0..blocks {
        let (_uses, defs, complete) = block_use_def(function, block);
        report.complete &= complete;
        block_defs.push(defs);
    }
    if function.vregs.len() > MASK_LIMIT {
        report.complete = false;
    }
    let mut defined_in = vec![BitMask256::full(); blocks];
    let mut defined_out = vec![BitMask256::empty(); blocks];
    defined_in[entry] = source_mask(function);
    let mut entry_out = defined_in[entry];
    entry_out.union_with(block_defs[entry]);
    defined_out[entry] = entry_out;
    loop {
        let mut changed = false;
        for block in 0..blocks {
            if block == entry || !reachable.get(block).copied().unwrap_or(false) {
                continue;
            }
            let mut incoming = None;
            for &pred in &preds[block] {
                if !reachable.get(pred).copied().unwrap_or(false) {
                    continue;
                }
                let out = defined_out[pred];
                incoming = Some(incoming.map_or(out, |current: BitMask256| {
                    let mut next = current;
                    next.intersect_with(out);
                    next
                }));
            }
            let next_in = incoming.unwrap_or_default();
            let mut next_out = next_in;
            next_out.union_with(block_defs[block]);
            if defined_in[block] != next_in || defined_out[block] != next_out {
                defined_in[block] = next_in;
                defined_out[block] = next_out;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for (block, &mask) in defined_in.iter().enumerate() {
        if reachable.get(block).copied().unwrap_or(false) {
            collect_use_before_def(function, block, mask, report);
        }
    }
    report.defined_in = defined_in;
}

fn collect_use_before_def(
    function: &MirFunction,
    block: usize,
    incoming: BitMask256,
    report: &mut TaintReport,
) {
    let mut defined = incoming;
    let mut collected = Vec::new();
    let Some(item) = function.blocks.get(block) else {
        return;
    };
    for instr in &item.instrs {
        collected.clear();
        collect_instr_uses(instr, &mut collected);
        for reg in &collected {
            let index = reg.index();
            if index >= MASK_LIMIT {
                report.complete = false;
            } else if !defined.contains(index) {
                report.uninitialized.push(UseBeforeDef {
                    function: function.name.clone(),
                    block,
                    vreg: index,
                });
            }
        }
        if let Some(dest) = defined_vreg(instr) {
            report.complete &= defined.insert(dest.index());
        }
    }
}

fn instr_tainted(instr: &MirInstr, taint: &BitMask256) -> bool {
    let mut uses = Vec::new();
    collect_instr_uses(instr, &mut uses);
    uses.iter().any(|reg| taint.contains(reg.index()))
}

fn apply_taint(
    function: &MirFunction,
    block: usize,
    mut taint: BitMask256,
    report: &mut TaintReport,
) -> BitMask256 {
    let Some(item) = function.blocks.get(block) else {
        return taint;
    };
    for instr in &item.instrs {
        match instr {
            MirInstr::ReadEvent { dest, .. } | MirInstr::Opaque { dest, .. } => {
                if dest.index() < MASK_LIMIT {
                    taint.insert(dest.index());
                }
            }
            MirInstr::Call {
                callee, args, dest, ..
            } => {
                let secret_args: Vec<usize> = args
                    .iter()
                    .map(|arg| arg.index())
                    .filter(|index| taint.contains(*index))
                    .collect();
                if !secret_args.is_empty() {
                    report.sinks.push(TaintSink {
                        function: function.name.clone(),
                        block,
                        callee: callee.index(),
                        secret_args,
                    });
                }
                if let Some(dest) = dest
                    && args.iter().any(|arg| taint.contains(arg.index()))
                    && dest.index() < MASK_LIMIT
                {
                    taint.insert(dest.index());
                }
            }
            _ => {
                if let Some(dest) = defined_vreg(instr)
                    && instr_tainted(instr, &taint)
                    && dest.index() < MASK_LIMIT
                {
                    taint.insert(dest.index());
                }
            }
        }
    }
    taint
}

fn solve_taint(function: &MirFunction, report: &mut TaintReport) {
    let blocks = function.blocks.len();
    let entry = function.entry.index();
    if blocks == 0 || entry >= blocks {
        return;
    }
    let succs = successors(function);
    let preds = predecessors(&succs);
    let reachable = reachable_blocks(&succs, entry);
    let base = source_mask(function);
    let mut tainted_in = vec![BitMask256::empty(); blocks];
    let mut tainted_out = vec![BitMask256::empty(); blocks];
    tainted_in[entry] = base;
    loop {
        let mut changed = false;
        for block in 0..blocks {
            if !reachable.get(block).copied().unwrap_or(false) {
                continue;
            }
            let mut incoming = if block == entry {
                base
            } else {
                BitMask256::empty()
            };
            for &pred in &preds[block] {
                if reachable.get(pred).copied().unwrap_or(false) {
                    incoming.union_with(tainted_out[pred]);
                }
            }
            let next_out = apply_taint(function, block, incoming, report);
            if tainted_in[block] != incoming || tainted_out[block] != next_out {
                tainted_in[block] = incoming;
                tainted_out[block] = next_out;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    report.tainted_out = tainted_out;
}

pub fn analyze_taint_function(function: &MirFunction) -> TaintReport {
    let mut report = TaintReport {
        complete: true,
        ..TaintReport::default()
    };
    solve_definite(function, &mut report);
    solve_taint(function, &mut report);
    report.uninitialized.sort();
    report.uninitialized.dedup();
    report.sinks.sort();
    report.sinks.dedup();
    report
}

pub fn audit_taint_program(program: &MirProgram) -> TaintReport {
    let mut combined = TaintReport {
        complete: true,
        ..TaintReport::default()
    };
    for function in &program.functions {
        if function.secret {
            continue;
        }
        let report = analyze_taint_function(function);
        combined.complete &= report.complete;
        combined.uninitialized.extend(report.uninitialized);
        combined.sinks.extend(report.sinks);
    }
    combined.uninitialized.sort();
    combined.uninitialized.dedup();
    combined.sinks.sort();
    combined.sinks.dedup();
    combined
}
