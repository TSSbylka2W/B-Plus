use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirVRegInfo};
use crate::opt_stream_fusion_ops::collect_uses;
use crate::opt_string_cfg::term_uses;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::{HashMap, HashSet};

struct Candidate {
    block: usize,
    position: usize,
    dest: MirVReg,
    dividend: MirVReg,
    mask: u64,
}

pub fn simplify_parity_remainders(function: &mut MirFunction) -> usize {
    let consts = single_consts(function);
    let candidates = find_candidates(function, &consts);
    if candidates.is_empty() {
        return 0;
    }
    let mut extra = Vec::new();
    let base = function.vregs.len();
    let mut per_block: HashMap<usize, Vec<&Candidate>> = HashMap::new();
    for candidate in &candidates {
        per_block
            .entry(candidate.block)
            .or_default()
            .push(candidate);
    }
    for (block_index, block) in function.blocks.iter_mut().enumerate() {
        let Some(replacements) = per_block.get(&block_index) else {
            continue;
        };
        let mut kept = Vec::with_capacity(block.instrs.len() + replacements.len());
        for (position, instr) in block.instrs.drain(..).enumerate() {
            let Some(candidate) = replacements
                .iter()
                .find(|candidate| candidate.position == position)
            else {
                kept.push(instr);
                continue;
            };
            let mask_reg = MirVReg::new(base.saturating_add(extra.len()));
            extra.push(MirVRegInfo {
                ty: Ty::Int(IntKind::I64),
                unique: false,
                disjoint: false,
            });
            kept.push(MirInstr::Const {
                dest: mask_reg,
                value: MirConst::Int(candidate.mask),
            });
            kept.push(MirInstr::Binary {
                dest: candidate.dest,
                op: BinaryOp::BitAnd,
                left: candidate.dividend,
                right: mask_reg,
            });
        }
        block.instrs = kept;
    }
    function.vregs.extend(extra);
    candidates.len()
}

fn single_consts(function: &MirFunction) -> HashMap<MirVReg, u64> {
    let mut counts: HashMap<MirVReg, usize> = HashMap::new();
    let mut values = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr) {
                *counts.entry(dest).or_insert(0) += 1;
            }
            if let MirInstr::Const {
                dest,
                value: MirConst::Int(bits),
            } = instr
            {
                values.insert(*dest, *bits);
            }
        }
    }
    values
        .into_iter()
        .filter(|(reg, _)| counts.get(reg).copied() == Some(1))
        .collect()
}

fn find_candidates(function: &MirFunction, consts: &HashMap<MirVReg, u64>) -> Vec<Candidate> {
    let zero_uses = zero_equality_use_map(function, consts);
    let mut candidates = Vec::new();
    for (block_index, block) in function.blocks.iter().enumerate() {
        for (position, instr) in block.instrs.iter().enumerate() {
            let MirInstr::Binary {
                dest,
                op: BinaryOp::Remainder,
                left,
                right,
            } = instr
            else {
                continue;
            };
            let Some(value) = consts.get(right).copied() else {
                continue;
            };
            if !(2..(1_u64 << 63)).contains(&value) || !value.is_power_of_two() {
                continue;
            }
            if !is_i64(function, *dest) || !is_i64(function, *left) {
                continue;
            }
            if !zero_uses.contains(dest) {
                continue;
            }
            candidates.push(Candidate {
                block: block_index,
                position,
                dest: *dest,
                dividend: *left,
                mask: value - 1,
            });
        }
    }
    candidates
}

fn is_i64(function: &MirFunction, reg: MirVReg) -> bool {
    matches!(
        function.vregs.get(reg.index()).map(|info| &info.ty),
        Some(Ty::Int(IntKind::I64))
    )
}

fn zero_equality_use_map(
    function: &MirFunction,
    consts: &HashMap<MirVReg, u64>,
) -> HashSet<MirVReg> {
    let mut allowed: HashSet<MirVReg> = HashSet::new();
    let mut bad: HashSet<MirVReg> = HashSet::new();
    let mut read = HashSet::new();
    for block in &function.blocks {
        for reg in term_uses(block.terminator.as_ref()) {
            bad.insert(reg);
        }
        for instr in &block.instrs {
            read.clear();
            collect_uses(instr, &mut read);
            match instr {
                MirInstr::Binary {
                    op: BinaryOp::Equal | BinaryOp::NotEqual,
                    left,
                    right,
                    ..
                } => {
                    for &reg in &read {
                        let valid = (reg == *left && consts.get(right).copied() == Some(0))
                            || (reg == *right && consts.get(left).copied() == Some(0));
                        if valid {
                            allowed.insert(reg);
                        } else {
                            bad.insert(reg);
                        }
                    }
                }
                _ => {
                    for &reg in &read {
                        bad.insert(reg);
                    }
                }
            }
        }
    }
    allowed.retain(|reg| !bad.contains(reg));
    allowed
}
