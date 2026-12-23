use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirVRegInfo};
use crate::opt_anf_emit::{candidate_cost, synthesize};
use crate::opt_anf_poly::{Parser, PureNode, pure_node};
use bpc_typecheck::Ty;
use std::collections::HashMap;

const MAX_INSTRS: usize = 8_000;
const MAX_REWRITES: usize = 24;
const MAX_BLOCK_INSTRS: usize = 1024;

struct BlockPure {
    pure: HashMap<usize, (MirVReg, PureNode)>,
    def_pos: HashMap<MirVReg, Option<usize>>,
}

fn collect_block_pure(
    instrs: &[MirInstr],
    types: &[Ty],
    def_counts: &HashMap<MirVReg, usize>,
) -> BlockPure {
    let mut pure = HashMap::new();
    let mut def_pos: HashMap<MirVReg, Option<usize>> = HashMap::new();
    for (pos, instr) in instrs.iter().enumerate() {
        if let Some(dest) = crate::opt::defined_vreg(instr) {
            let entry = def_pos.entry(dest).or_insert(Some(pos));
            *entry = entry.and_then(|old| (old == pos).then_some(pos));
        }
        if let Some((dest, node)) = pure_node(instr, types)
            && def_counts.get(&dest).copied() == Some(1)
        {
            pure.insert(pos, (dest, node));
        }
    }
    BlockPure { pure, def_pos }
}

struct PlanInput<'a> {
    types: &'a [Ty],
    def_counts: &'a HashMap<MirVReg, usize>,
    use_counts: &'a HashMap<MirVReg, usize>,
    base: usize,
}

struct PlanOutput {
    removed: Vec<bool>,
    replacements: HashMap<usize, Vec<MirInstr>>,
}

fn plan_block(
    instrs: &[MirInstr],
    data: &BlockPure,
    input: &PlanInput<'_>,
    extra: &mut Vec<MirVRegInfo>,
    rewrites: &mut usize,
) -> PlanOutput {
    let count = instrs.len();
    let mut removed = vec![false; count];
    let mut replacements: HashMap<usize, Vec<MirInstr>> = HashMap::new();
    for pos in (0..count).rev() {
        if *rewrites >= MAX_REWRITES {
            break;
        }
        if removed.get(pos).copied().unwrap_or(true) {
            continue;
        }
        let Some(&(dest, _)) = data.pure.get(&pos) else {
            continue;
        };
        let (poly, internals) = {
            let mut parser = Parser {
                pure: &data.pure,
                def_pos: &data.def_pos,
                def_counts: input.def_counts,
                use_counts: input.use_counts,
                removed: &removed,
                internals: Vec::new(),
            };
            let Some(poly) = parser.node(pos, 0) else {
                continue;
            };
            (poly, parser.internals)
        };
        let chain_len = 1_usize.saturating_add(internals.len());
        if candidate_cost(&poly) >= chain_len {
            continue;
        }
        let Some(ty) = input.types.get(dest.index()).cloned() else {
            continue;
        };
        let checkpoint = extra.len();
        let replacement = synthesize(&poly, dest, ty, extra, input.base);
        if replacement.len() >= chain_len {
            extra.truncate(checkpoint);
            continue;
        }
        for internal in internals {
            if let Some(flag) = removed.get_mut(internal) {
                *flag = true;
            }
        }
        replacements.insert(pos, replacement);
        *rewrites = rewrites.saturating_add(1);
    }
    PlanOutput {
        removed,
        replacements,
    }
}

fn apply_plan(instrs: &mut Vec<MirInstr>, mut plan: PlanOutput) -> bool {
    if plan.replacements.is_empty() && !plan.removed.iter().any(|flag| *flag) {
        return false;
    }
    let old = std::mem::take(instrs);
    let mut kept = Vec::with_capacity(old.len());
    for (pos, instr) in old.into_iter().enumerate() {
        if plan.removed.get(pos).copied().unwrap_or(false) {
            continue;
        }
        if let Some(replacement) = plan.replacements.remove(&pos) {
            kept.extend(replacement);
        } else {
            kept.push(instr);
        }
    }
    *instrs = kept;
    true
}

fn process_block(
    instrs: &mut Vec<MirInstr>,
    types: &[Ty],
    def_counts: &HashMap<MirVReg, usize>,
    use_counts: &HashMap<MirVReg, usize>,
    base: usize,
    extra: &mut Vec<MirVRegInfo>,
    rewrites: &mut usize,
) {
    let data = collect_block_pure(instrs, types, def_counts);
    let input = PlanInput {
        types,
        def_counts,
        use_counts,
        base,
    };
    let plan = plan_block(instrs, &data, &input, extra, rewrites);
    apply_plan(instrs, plan);
}

pub fn simplify_anf(function: &mut MirFunction) -> bool {
    let instr_count: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    if instr_count > MAX_INSTRS {
        return false;
    }
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    let mut def_counts: HashMap<MirVReg, usize> = HashMap::new();
    let mut use_counts: HashMap<MirVReg, usize> = HashMap::new();
    for param in &function.params {
        *def_counts.entry(*param).or_insert(0) += 1;
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr) {
                *def_counts.entry(dest).or_insert(0) += 1;
            }
            for reg in crate::opt_string_cfg::instr_uses(instr) {
                *use_counts.entry(reg).or_insert(0) += 1;
            }
        }
        for reg in crate::opt_string_cfg::term_uses(block.terminator.as_ref()) {
            *use_counts.entry(reg).or_insert(0) += 1;
        }
    }
    let base = function.vregs.len();
    let mut extra: Vec<MirVRegInfo> = Vec::new();
    let mut rewrites = 0_usize;
    let blocks = function.blocks.len();
    for index in 0..blocks {
        let Some(block) = function.blocks.get_mut(index) else {
            break;
        };
        if block.instrs.len() > MAX_BLOCK_INSTRS {
            continue;
        }
        process_block(
            &mut block.instrs,
            &types,
            &def_counts,
            &use_counts,
            base,
            &mut extra,
            &mut rewrites,
        );
    }
    function.vregs.extend(extra);
    rewrites > 0
}
