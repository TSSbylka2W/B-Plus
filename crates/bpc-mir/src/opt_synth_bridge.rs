use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_string_cfg::instr_uses;
use crate::opt_synth_expr::{Emitter, build_expressions, slice_cost};
use crate::opt_synth_facts::{definition_counts, eligible, is_i64, use_counts};
use bpc_synth::{Algebra, optimize_expr, parse_expr_text};
use std::collections::{HashMap, HashSet};

const MAX_REWRITES: usize = 32;
const MAX_SLICE: usize = 24;
const MAX_BLOCK_INSTRS: usize = 2_048;

pub fn optimize_synth_bridge(function: &mut MirFunction) -> bool {
    let mut changed = false;
    for _ in 0..MAX_REWRITES {
        if !rewrite_once(function) {
            break;
        }
        changed = true;
    }
    changed
}

fn output_dests(slice: &[MirInstr], uses: &[u32]) -> Option<Vec<MirVReg>> {
    let mut defined = HashSet::new();
    let mut internal: HashMap<MirVReg, u32> = HashMap::new();
    for instr in slice {
        defined.insert(crate::opt::defined_vreg(instr)?);
    }
    let mut ordered = Vec::new();
    for instr in slice {
        let dest = crate::opt::defined_vreg(instr)?;
        if !ordered.contains(&dest) {
            ordered.push(dest);
        }
        for reg in instr_uses(instr) {
            if defined.contains(&reg) {
                let slot = internal.entry(reg).or_insert(0);
                *slot = slot.saturating_add(1);
            }
        }
    }
    let outputs: Vec<MirVReg> = ordered
        .into_iter()
        .filter(|dest| {
            let total = uses.get(dest.index()).copied().unwrap_or(0);
            let inside = internal.get(dest).copied().unwrap_or(0);
            total > inside
        })
        .collect();
    (!outputs.is_empty()).then_some(outputs)
}

fn collect_variables(
    function: &MirFunction,
    slice: &[MirInstr],
) -> Option<HashMap<String, MirVReg>> {
    let mut defined = HashSet::new();
    for instr in slice {
        defined.insert(crate::opt::defined_vreg(instr)?);
    }
    let mut variables = HashMap::new();
    for instr in slice {
        for reg in instr_uses(instr) {
            if defined.contains(&reg) {
                continue;
            }
            if !is_i64(function, reg) {
                return None;
            }
            variables.insert(format!("v{}", reg.index()), reg);
        }
    }
    Some(variables)
}

fn emit_outputs(
    expressions: &HashMap<MirVReg, String>,
    outputs: &[MirVReg],
    emitter: &mut Emitter<'_>,
) -> Option<()> {
    for dest in outputs {
        let text = expressions.get(dest)?;
        let parsed = parse_expr_text(text)?;
        let (optimized, _) = optimize_expr(&parsed, Algebra::Ring)?;
        emitter.emit(&optimized, Some(*dest), 0)?;
    }
    Some(())
}

fn plan_slice(
    function: &MirFunction,
    block_index: usize,
    start: usize,
    end: usize,
    uses: &[u32],
) -> Option<crate::opt_egraph::Plan> {
    let block = function.blocks.get(block_index)?;
    let slice = block.instrs.get(start..end)?;
    let outputs = output_dests(slice, uses)?;
    let variables = collect_variables(function, slice)?;
    let expressions = build_expressions(&block.instrs, start, end, &variables)?;
    let mut emitter = Emitter {
        variables: &variables,
        memo: HashMap::new(),
        instrs: Vec::new(),
        extras: Vec::new(),
        base: function.vregs.len(),
    };
    emit_outputs(&expressions, &outputs, &mut emitter)?;
    let original_cost = slice_cost(slice);
    let emitted_cost = slice_cost(&emitter.instrs);
    let shorter = emitter.instrs.len() < slice.len();
    let cheaper = emitter.instrs.len() == slice.len() && emitted_cost < original_cost;
    if !shorter && !cheaper {
        return None;
    }
    Some(crate::opt_egraph::Plan {
        block: block_index,
        start,
        count: slice.len(),
        emission: crate::opt_egraph_emit::Emission {
            instrs: emitter.instrs,
            extra: emitter.extras,
        },
    })
}

fn plan_block(
    function: &MirFunction,
    block_index: usize,
    defs: &[u32],
    uses: &[u32],
) -> Option<crate::opt_egraph::Plan> {
    let block = function.blocks.get(block_index)?;
    if block.instrs.len() > MAX_BLOCK_INSTRS {
        return None;
    }
    let mut position = 0;
    while position < block.instrs.len() {
        if !eligible(function, defs, &block.instrs[position]) {
            position += 1;
            continue;
        }
        let mut end = position + 1;
        while end < block.instrs.len() && eligible(function, defs, &block.instrs[end]) {
            end += 1;
        }
        let length = end - position;
        if length <= MAX_SLICE
            && let Some(plan) = plan_slice(function, block_index, position, end, uses)
        {
            return Some(plan);
        }
        position = end;
    }
    None
}

fn rewrite_once(function: &mut MirFunction) -> bool {
    let defs = definition_counts(function);
    let uses = use_counts(function);
    for block in 0..function.blocks.len() {
        let Some(plan) = plan_block(function, block, &defs, &uses) else {
            continue;
        };
        let Some(target) = function.blocks.get_mut(plan.block) else {
            return false;
        };
        let end = plan.start.saturating_add(plan.count);
        if end > target.instrs.len() {
            return false;
        }
        let mut kept = Vec::with_capacity(target.instrs.len());
        kept.extend(target.instrs.drain(..plan.start));
        kept.extend(plan.emission.instrs);
        kept.extend(target.instrs.drain(plan.count..));
        target.instrs = kept;
        function.vregs.extend(plan.emission.extra);
        return true;
    }
    false
}
