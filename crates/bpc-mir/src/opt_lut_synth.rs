use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use bpc_parser::ast::BinaryOp;
use std::collections::HashMap;

pub struct ChainStep {
    pub condition: MirVReg,
    pub then_value: MirVReg,
}

pub struct Candidate {
    pub position: usize,
    pub dest: MirVReg,
    pub source: MirVReg,
    pub steps: Vec<ChainStep>,
    pub fallback: MirVReg,
}

#[derive(Clone, Copy)]
struct ConstDef {
    pos: usize,
    value: i64,
}

#[derive(Clone, Copy)]
struct BinaryDef {
    pos: usize,
    op: BinaryOp,
    left: MirVReg,
    right: MirVReg,
}

#[derive(Clone, Copy)]
struct SelectDef {
    pos: usize,
    condition: MirVReg,
    then_value: MirVReg,
    else_value: MirVReg,
}

#[derive(Clone, Copy)]
struct CopyDef {
    pos: usize,
    source: MirVReg,
}

#[derive(Default)]
struct BlockDefs {
    consts: HashMap<MirVReg, ConstDef>,
    binaries: HashMap<MirVReg, BinaryDef>,
    selects: HashMap<MirVReg, SelectDef>,
    copies: HashMap<MirVReg, CopyDef>,
    positions: HashMap<MirVReg, usize>,
}

fn definition_counts(function: &MirFunction) -> HashMap<MirVReg, usize> {
    let mut counts = HashMap::new();
    for param in &function.params {
        *counts.entry(*param).or_insert(0) += 1;
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr) {
                *counts.entry(dest).or_insert(0) += 1;
            }
        }
    }
    counts
}

pub fn synthesize_luts(function: &mut MirFunction) -> bool {
    let counts = definition_counts(function);
    let mut changed = false;
    for block_index in 0..function.blocks.len() {
        let Some(candidate) = find_candidate(function, block_index, &counts) else {
            continue;
        };
        if crate::opt_lut_synth_emit::apply_candidate(function, block_index, &candidate) {
            changed = true;
        }
    }
    changed
}

fn collect_defs(instrs: &[MirInstr], counts: &HashMap<MirVReg, usize>) -> BlockDefs {
    let mut defs = BlockDefs::default();
    for (position, instr) in instrs.iter().enumerate() {
        if let Some(dest) = crate::opt::defined_vreg(instr)
            && counts.get(&dest).copied() == Some(1)
        {
            defs.positions.insert(dest, position);
        } else {
            continue;
        }
        match instr {
            MirInstr::Copy { dest, source } => {
                defs.copies.insert(
                    *dest,
                    CopyDef {
                        pos: position,
                        source: *source,
                    },
                );
            }
            MirInstr::Const {
                dest,
                value: MirConst::Int(bits),
            } => {
                defs.consts.insert(
                    *dest,
                    ConstDef {
                        pos: position,
                        value: bits.cast_signed(),
                    },
                );
            }
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } => {
                defs.binaries.insert(
                    *dest,
                    BinaryDef {
                        pos: position,
                        op: *op,
                        left: *left,
                        right: *right,
                    },
                );
            }
            MirInstr::Select {
                dest,
                condition,
                then_value,
                else_value,
            } => {
                defs.selects.insert(
                    *dest,
                    SelectDef {
                        pos: position,
                        condition: *condition,
                        then_value: *then_value,
                        else_value: *else_value,
                    },
                );
            }
            _ => {}
        }
    }
    defs
}

fn find_candidate(
    function: &MirFunction,
    block_index: usize,
    counts: &HashMap<MirVReg, usize>,
) -> Option<Candidate> {
    let block = function.blocks.get(block_index)?;
    let defs = collect_defs(&block.instrs, counts);
    for (position, instr) in block.instrs.iter().enumerate().rev() {
        let MirInstr::Select { dest, .. } = instr else {
            continue;
        };
        if defs.selects.get(dest).map(|entry| entry.pos) != Some(position) {
            continue;
        }
        if let Some(candidate) = build_candidate(position, *dest, &defs, counts) {
            return Some(candidate);
        }
    }
    None
}

fn follow_copies(
    mut reg: MirVReg,
    limit: usize,
    defs: &BlockDefs,
    counts: &HashMap<MirVReg, usize>,
) -> Option<(MirVReg, usize)> {
    let mut bound = limit;
    for _ in 0..8 {
        let Some(copy) = defs.copies.get(&reg).copied() else {
            return Some((reg, bound));
        };
        if counts.get(&reg).copied() != Some(1) || copy.pos >= bound {
            return None;
        }
        bound = copy.pos;
        reg = copy.source;
    }
    None
}
fn build_candidate(
    position: usize,
    dest: MirVReg,
    defs: &BlockDefs,
    counts: &HashMap<MirVReg, usize>,
) -> Option<Candidate> {
    let mut steps = Vec::new();
    let mut source: Option<MirVReg> = None;
    let mut current = dest;
    let mut previous = position.saturating_add(1);
    loop {
        let select = *defs.selects.get(&current)?;
        if select.pos >= previous {
            return None;
        }
        let condition_source = match_condition(select.condition, select.pos, defs, counts)?;
        if let Some(existing) = source {
            if existing != condition_source {
                return None;
            }
        } else {
            source = Some(condition_source);
        }
        let (then_reg, then_bound) = follow_copies(select.then_value, select.pos, defs, counts)?;
        let then_pos = *defs.positions.get(&then_reg)?;
        let then_const = defs.consts.get(&then_reg)?;
        if then_pos >= then_bound || then_const.pos >= then_bound {
            return None;
        }
        steps.push(ChainStep {
            condition: select.condition,
            then_value: then_reg,
        });
        let (else_reg, else_bound) = follow_copies(select.else_value, select.pos, defs, counts)?;
        if defs.selects.contains_key(&else_reg) {
            current = else_reg;
            previous = else_bound;
            continue;
        }
        let fallback_pos = *defs.positions.get(&else_reg)?;
        let fallback_const = defs.consts.get(&else_reg)?;
        if fallback_pos >= else_bound || fallback_const.pos >= else_bound {
            return None;
        }
        if steps.len() > 32 {
            return None;
        }
        return Some(Candidate {
            position,
            dest,
            source: source?,
            steps,
            fallback: else_reg,
        });
    }
}

fn match_condition(
    condition: MirVReg,
    select_pos: usize,
    defs: &BlockDefs,
    counts: &HashMap<MirVReg, usize>,
) -> Option<MirVReg> {
    let binary = *defs.binaries.get(&condition)?;
    if binary.op != BinaryOp::Equal || binary.pos >= select_pos {
        return None;
    }
    let (key, source) = if let Some(key) = defs.consts.get(&binary.right) {
        (key, binary.left)
    } else {
        (defs.consts.get(&binary.left)?, binary.right)
    };
    if key.pos < binary.pos
        && (0..=15).contains(&key.value)
        && masked_source(source, binary.pos, defs, counts).is_some()
    {
        return Some(source);
    }
    None
}

fn masked_source(
    reg: MirVReg,
    limit: usize,
    defs: &BlockDefs,
    counts: &HashMap<MirVReg, usize>,
) -> Option<()> {
    if counts.get(&reg).copied() != Some(1) {
        return None;
    }
    let binary = *defs.binaries.get(&reg)?;
    if binary.op != BinaryOp::BitAnd || binary.pos >= limit {
        return None;
    }
    let mask = [
        defs.consts.get(&binary.left),
        defs.consts.get(&binary.right),
    ]
    .into_iter()
    .flatten()
    .find(|entry| entry.pos < binary.pos)?
    .value;
    (0..=15).contains(&mask).then_some(())
}
