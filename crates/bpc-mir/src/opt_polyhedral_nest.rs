use crate::ids::MirVReg;
use crate::ir::MirFunction;
use crate::opt::defined_vreg;
use crate::opt_polyhedral_affine::Affine;
use crate::opt_polyhedral_body::analyze_body;
use crate::opt_polyhedral_env::{Access, AffineEnv};
use crate::opt_polyhedral_pure::{instrs_defs, pure_instruction};
use crate::opt_polyhedral_structure::{Basic, StartValue, index_map, parse_chain};
use crate::opt_polyhedral_structure_check::{collect_trampolines, validate_structure};
use crate::opt_stream_fusion_loops::predecessors;
use std::collections::HashSet;

#[derive(Clone, Debug)]
pub struct Level {
    pub header: usize,
    pub preheader: usize,
    pub latch: usize,
    pub body: usize,
    pub exit: usize,
    pub index: MirVReg,
    pub start: StartValue,
    pub start_position: usize,
    pub start_affine: Affine,
    pub end: MirVReg,
    pub end_affine: Affine,
}

#[derive(Clone, Debug)]
pub struct Nest {
    pub levels: Vec<Level>,
    pub blocks: Vec<usize>,
    pub accesses: Vec<Access>,
}

pub fn analyze_nests(function: &MirFunction) -> Vec<Nest> {
    let preds = predecessors(function);
    let mut nests: Vec<Nest> = Vec::new();
    for header in 0..function.blocks.len() {
        if let Some(nest) = analyze_nest(function, &preds, header) {
            nests.push(nest);
        }
    }
    let sets: Vec<HashSet<usize>> = nests
        .iter()
        .map(|nest| nest.blocks.iter().copied().collect())
        .collect();
    let mut kept = Vec::new();
    for (index, nest) in nests.iter().enumerate() {
        let header = nest.levels.first().map_or(usize::MAX, |level| level.header);
        let nested_elsewhere = nests.iter().enumerate().any(|(other, _)| {
            other != index
                && sets
                    .get(other)
                    .is_some_and(|blocks| blocks.contains(&header))
        });
        if !nested_elsewhere {
            kept.push(nest.clone());
        }
    }
    kept.sort_by_key(|nest| nest.levels.first().map_or(usize::MAX, |level| level.header));
    kept
}

fn analyze_nest(function: &MirFunction, preds: &[Vec<usize>], header: usize) -> Option<Nest> {
    let basics = parse_chain(function, preds, header)?;
    let body_block = basics.last()?.then_block;
    validate_structure(function, preds, &basics, body_block)?;
    let mut blocks: Vec<usize> = Vec::new();
    for basic in &basics {
        blocks.extend([basic.header, basic.preheader, basic.latch, basic.then_block]);
    }
    blocks.extend(collect_trampolines(function, &basics, body_block)?);
    blocks.sort_unstable();
    blocks.dedup();
    let block_set: HashSet<usize> = blocks.iter().copied().collect();
    let indices = index_map(&basics)?;
    let index_set: HashSet<MirVReg> = indices.keys().copied().collect();
    let env = AffineEnv::build(function, &indices);
    let defined = defined_registers(function, &block_set);
    let levels = build_levels(function, &basics, &env, &defined)?;
    enforce_preheader_purity(function, &levels)?;
    let body_info = analyze_body(function, body_block, &index_set, &block_set, &env)?;
    if body_info.defined.iter().any(|reg| index_set.contains(reg)) {
        return None;
    }
    Some(Nest {
        levels,
        blocks,
        accesses: body_info.accesses,
    })
}

fn defined_registers(function: &MirFunction, blocks: &HashSet<usize>) -> HashSet<MirVReg> {
    let mut defined = HashSet::new();
    for &block_index in blocks {
        if let Some(block) = function.blocks.get(block_index) {
            defined.extend(instrs_defs(&block.instrs));
        }
    }
    defined
}

fn build_levels(
    function: &MirFunction,
    basics: &[Basic],
    env: &AffineEnv,
    defined: &HashSet<MirVReg>,
) -> Option<Vec<Level>> {
    let mut levels = Vec::with_capacity(basics.len());
    for (position, basic) in basics.iter().enumerate() {
        if defines_in_cycle(function, basics, position, basic.end) {
            return None;
        }
        let start_affine = match basic.start {
            StartValue::Constant(value) => Affine::constant(i128::from(value)),
            StartValue::Register(source) => resolve(env, defined, source)?,
        };
        let end_affine = resolve(env, defined, basic.end)?;
        levels.push(Level {
            header: basic.header,
            preheader: basic.preheader,
            latch: basic.latch,
            body: basic.then_block,
            exit: basic.else_block,
            index: basic.index,
            start: basic.start,
            start_position: basic.start_position,
            start_affine,
            end: basic.end,
            end_affine,
        });
    }
    Some(levels)
}

pub fn resolve(env: &AffineEnv, defined: &HashSet<MirVReg>, reg: MirVReg) -> Option<Affine> {
    if let Some(value) = env.value(reg) {
        return Some(value.clone());
    }
    if defined.contains(&reg) {
        return None;
    }
    Some(Affine::invariant(reg))
}

fn enforce_preheader_purity(function: &MirFunction, levels: &[Level]) -> Option<()> {
    for level in levels.iter().skip(1) {
        let block = function.blocks.get(level.preheader)?;
        if !block.instrs.iter().all(pure_instruction) {
            return None;
        }
    }
    Some(())
}

fn defines_in_cycle(
    function: &MirFunction,
    basics: &[Basic],
    position: usize,
    reg: MirVReg,
) -> bool {
    basics.iter().skip(position).any(|basic| {
        [basic.header, basic.latch, basic.then_block]
            .into_iter()
            .any(|block_index| {
                function.blocks.get(block_index).is_some_and(|block| {
                    block
                        .instrs
                        .iter()
                        .any(|instr| defined_vreg(instr) == Some(reg))
                })
            })
    })
}
