use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt_bce_refine::{Compare, refine};
use crate::opt_dom::Dominators;
use crate::opt_range::{MAX_VALUE, MIN_VALUE, Range, get};
use bpc_parser::ast::BinaryOp;
use std::collections::HashMap;

pub(super) fn is_compare(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
    )
}

pub(super) fn block_compares(function: &MirFunction) -> Vec<HashMap<MirVReg, Compare>> {
    function
        .blocks
        .iter()
        .map(|block| {
            let mut map = HashMap::new();
            let mut zeros: Vec<MirVReg> = Vec::new();
            for instr in &block.instrs {
                match instr {
                    MirInstr::Const {
                        dest,
                        value: MirConst::Int(0),
                    } => {
                        zeros.push(*dest);
                    }
                    MirInstr::Select {
                        dest,
                        condition,
                        then_value,
                        else_value,
                    } if zeros.contains(else_value) => {
                        map.insert(
                            *dest,
                            Compare {
                                op: BinaryOp::LogicalAnd,
                                left: *condition,
                                right: *then_value,
                            },
                        );
                    }
                    MirInstr::Binary {
                        dest,
                        op,
                        left,
                        right,
                    } if is_compare(*op) || *op == BinaryOp::LogicalAnd => {
                        map.insert(
                            *dest,
                            Compare {
                                op: *op,
                                left: *left,
                                right: *right,
                            },
                        );
                    }
                    MirInstr::Copy { dest, source } => {
                        if let Some(compare) = map.get(source).copied() {
                            map.insert(*dest, compare);
                        } else {
                            map.remove(dest);
                        }
                    }
                    other => {
                        if let Some(dest) = crate::opt::defined_vreg(other) {
                            map.remove(&dest);
                        }
                    }
                }
            }
            map
        })
        .collect()
}

pub(super) fn block_products(function: &MirFunction) -> Vec<HashMap<MirVReg, (MirVReg, MirVReg)>> {
    function
        .blocks
        .iter()
        .map(|block| {
            let mut map = HashMap::new();
            for instr in &block.instrs {
                let Some(dest) = crate::opt::defined_vreg(instr) else {
                    continue;
                };
                match instr {
                    MirInstr::Binary {
                        op: BinaryOp::Multiply,
                        left,
                        right,
                        ..
                    } => {
                        map.insert(dest, (*left, *right));
                    }
                    _ => {
                        map.remove(&dest);
                    }
                }
            }
            map
        })
        .collect()
}

pub(super) fn compare_thresholds(function: &MirFunction) -> Vec<i64> {
    let mut def_counts: HashMap<MirVReg, usize> = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr) {
                *def_counts.entry(dest).or_insert(0) += 1;
            }
        }
    }
    let mut consts: HashMap<MirVReg, i64> = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::Const {
                dest,
                value: MirConst::Int(bits),
            } = instr
                && def_counts.get(dest).copied() == Some(1)
            {
                consts.insert(*dest, bits.cast_signed());
            }
        }
    }
    let mut thresholds = Vec::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::Binary {
                op, left, right, ..
            } = instr
                && is_compare(*op)
            {
                for reg in [*left, *right] {
                    if let Some(value) = consts.get(&reg).copied()
                        && value >= 0
                    {
                        thresholds.push(value);
                    }
                }
            }
        }
    }
    thresholds.sort_unstable();
    thresholds.dedup();
    thresholds
}

pub(super) fn global_compares(
    function: &MirFunction,
    compares: &[HashMap<MirVReg, Compare>],
) -> HashMap<MirVReg, (usize, Compare)> {
    let mut counts: HashMap<MirVReg, usize> = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr) {
                *counts.entry(dest).or_insert(0) += 1;
            }
        }
    }
    let mut result = HashMap::new();
    for (block_index, map) in compares.iter().enumerate() {
        for (reg, compare) in map {
            if counts.get(reg).copied() == Some(1) {
                result.insert(*reg, (block_index, *compare));
            }
        }
    }
    result
}

pub(super) struct CompareScope<'a> {
    pub(super) local: Option<&'a HashMap<MirVReg, Compare>>,
    pub(super) global: &'a HashMap<MirVReg, (usize, Compare)>,
    pub(super) dominators: &'a Dominators,
    pub(super) block: usize,
}

impl CompareScope<'_> {
    fn get(&self, reg: MirVReg) -> Option<Compare> {
        self.local
            .and_then(|map| map.get(&reg).copied())
            .or_else(|| {
                self.global
                    .get(&reg)
                    .filter(|(definition, _)| self.dominators.dominates(*definition, self.block))
                    .map(|(_, compare)| *compare)
            })
    }
}

pub(super) fn refine_branch(
    state: &mut [Range],
    scope: &CompareScope<'_>,
    condition: MirVReg,
    positive: bool,
    products: Option<&HashMap<MirVReg, (MirVReg, MirVReg)>>,
) -> bool {
    let Some(compare) = scope.get(condition) else {
        return true;
    };
    if compare.op != BinaryOp::LogicalAnd {
        return refine(state, Some(compare), positive, products);
    }
    if !positive {
        return true;
    }
    refine_branch(state, scope, compare.left, true, products)
        && refine_branch(state, scope, compare.right, true, products)
}

pub(super) fn proven(state: &[Range], index: MirVReg, length: MirVReg) -> bool {
    let index = get(state, index);
    let length = get(state, length);
    index.lo >= 0 && length.lo > 0 && index.hi < length.lo
}

pub(super) fn widen_range(current: Range, incoming: Range, thresholds: &[i64]) -> Range {
    let lo = if incoming.lo < current.lo {
        MIN_VALUE
    } else {
        current.lo
    };
    let hi = if incoming.hi > current.hi {
        thresholds
            .iter()
            .copied()
            .find(|value| *value >= incoming.hi)
            .unwrap_or(MAX_VALUE)
    } else {
        current.hi
    };
    Range { lo, hi }
}
