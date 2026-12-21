use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt_lattice::Fact;
use crate::opt_range::{MAX_VALUE, MIN_VALUE, Range};
use bpc_parser::ast::BinaryOp;

const MAX_THRESHOLDS: usize = 32;

pub fn collect_thresholds(function: &MirFunction) -> Vec<i64> {
    let mut thresholds = Vec::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            let MirInstr::Binary {
                op, left, right, ..
            } = instr
            else {
                continue;
            };
            if !is_compare(*op) {
                continue;
            }
            for reg in [left, right] {
                let Some(value) = single_int_const(function, *reg) else {
                    continue;
                };
                if !thresholds.contains(&value) && thresholds.len() < MAX_THRESHOLDS {
                    thresholds.push(value);
                }
            }
        }
    }
    thresholds.sort_unstable();
    thresholds
}

fn is_compare(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
            | BinaryOp::Equal
            | BinaryOp::NotEqual
    )
}

fn single_int_const(function: &MirFunction, reg: crate::ids::MirVReg) -> Option<i64> {
    let mut found = None;
    for block in &function.blocks {
        for instr in &block.instrs {
            if crate::opt::defined_vreg(instr) != Some(reg) {
                continue;
            }
            let MirInstr::Const {
                value: MirConst::Int(bits),
                ..
            } = instr
            else {
                return None;
            };
            if found.is_some() {
                return None;
            }
            found = Some(i64::from_ne_bytes(bits.to_ne_bytes()));
        }
    }
    found
}

pub fn widen_range(current: Range, incoming: Range, thresholds: &[i64]) -> Range {
    let lo = if incoming.lo < current.lo {
        thresholds
            .iter()
            .copied()
            .filter(|threshold| *threshold <= incoming.lo)
            .max()
            .unwrap_or(MIN_VALUE)
    } else {
        current.lo
    };
    let hi = if incoming.hi > current.hi {
        thresholds
            .iter()
            .copied()
            .filter(|threshold| *threshold >= incoming.hi)
            .min()
            .unwrap_or(MAX_VALUE)
    } else {
        current.hi
    };
    Range { lo, hi }
}

pub fn widen_fact(current: Fact, incoming: Fact, thresholds: &[i64]) -> Fact {
    Fact {
        range: widen_range(current.range, incoming.range, thresholds),
        congruence: current.congruence.join(incoming.congruence),
        bits: current.bits.join(incoming.bits),
    }
}

pub fn narrow_fact(current: Fact, incoming: Fact) -> Fact {
    let range = Range {
        lo: current.range.lo.max(incoming.range.lo),
        hi: current.range.hi.min(incoming.range.hi),
    };
    if range.lo > range.hi {
        return current;
    }
    let bits = current.bits.meet(incoming.bits).unwrap_or(current.bits);
    let congruence = current
        .congruence
        .meet(incoming.congruence)
        .unwrap_or(current.congruence);
    Fact {
        range,
        congruence,
        bits,
    }
}
