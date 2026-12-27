use crate::ir::{MirFunction, MirInstr, MirProgram, MirTerminator};
use crate::opt::defined_vreg;
use crate::opt_galois_sparse::solve;
use crate::opt_lattice::Fact;
use crate::opt_lattice_sparse::{Scratch, transfer_instr};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum XrayIssue {
    ShiftOutOfRange {
        function: String,
        block: usize,
        amount: i64,
    },
    DivideByZero {
        function: String,
        block: usize,
    },
    SignedDivisionOverflow {
        function: String,
        block: usize,
    },
    HighBitsLost {
        function: String,
        block: usize,
        bits: u32,
    },
}

#[derive(Clone, Debug)]
pub struct XrayReport {
    pub issues: Vec<XrayIssue>,
    pub facts: Vec<Fact>,
    pub mul_high_sites: usize,
    pub shift_sites: usize,
    pub solved: bool,
}

fn mul_high_fact(left: Fact, right: Fact) -> Fact {
    if let (Some(first), Some(second)) = (left.exact(), right.exact()) {
        let product = u128::from(first) * u128::from(second);
        let high = u64::try_from(product >> 64).unwrap_or(0);
        return Fact::constant_bits(high);
    }
    if left.bits.is_zero() || right.bits.is_zero() {
        return Fact::constant_bits(0);
    }
    let upper = !0_u64 << 32;
    if left.bits.zeros & upper == upper && right.bits.zeros & upper == upper {
        return Fact::constant_bits(0);
    }
    Fact::top()
}

fn target_bounds(kind: IntKind) -> (i128, i128) {
    let bits = kind.bits();
    if bits == 64 {
        return if kind.is_signed() {
            (i128::from(i64::MIN), i128::from(i64::MAX))
        } else {
            (0, i128::from(u64::MAX))
        };
    }
    let span = 1_i128 << bits;
    if kind.is_signed() {
        (-(span / 2), span / 2 - 1)
    } else {
        (0, span - 1)
    }
}

fn shift_amount(fact: Fact) -> Option<i64> {
    fact.exact().map(|bits| bits.cast_signed())
}

fn check_binary(
    function: &MirFunction,
    block: usize,
    op: BinaryOp,
    left: Fact,
    right: Fact,
    issues: &mut Vec<XrayIssue>,
    shift_sites: &mut usize,
) {
    match op {
        BinaryOp::ShiftLeft | BinaryOp::ShiftRight => {
            *shift_sites += 1;
            if let Some(amount) = shift_amount(right)
                && !(0..64).contains(&amount)
            {
                issues.push(XrayIssue::ShiftOutOfRange {
                    function: function.name.clone(),
                    block,
                    amount,
                });
            }
        }
        BinaryOp::Divide | BinaryOp::Remainder => {
            let zero = right.exact().is_some_and(|bits| bits == 0);
            if zero {
                issues.push(XrayIssue::DivideByZero {
                    function: function.name.clone(),
                    block,
                });
                return;
            }
            let min = i64::MIN.cast_unsigned();
            let minus_one = (-1_i64).cast_unsigned();
            if left.exact() == Some(min)
                && right.exact() == Some(minus_one)
                && op == BinaryOp::Divide
            {
                issues.push(XrayIssue::SignedDivisionOverflow {
                    function: function.name.clone(),
                    block,
                });
            }
        }
        _ => {}
    }
}

fn check_cast(
    function: &MirFunction,
    block: usize,
    operand: Fact,
    target: &Ty,
    issues: &mut Vec<XrayIssue>,
) {
    let Ty::Int(kind) = target else {
        return;
    };
    let (lo, hi) = target_bounds(*kind);
    let source_lo = i128::from(operand.range.lo);
    let source_hi = i128::from(operand.range.hi);
    if source_lo < lo || source_hi > hi {
        issues.push(XrayIssue::HighBitsLost {
            function: function.name.clone(),
            block,
            bits: kind.bits(),
        });
    }
}

fn record_fact(facts: &mut [Fact], dest: crate::ids::MirVReg, fact: Fact) {
    if let Some(slot) = facts.get_mut(dest.index()) {
        *slot = if *slot == Fact::top() {
            fact
        } else {
            slot.join(fact)
        };
    }
}

pub fn xray_function(function: &MirFunction) -> XrayReport {
    let mut report = XrayReport {
        issues: Vec::new(),
        facts: vec![Fact::top(); function.vregs.len()],
        mul_high_sites: 0,
        shift_sites: 0,
        solved: false,
    };
    let Some(solution) = solve(function) else {
        return report;
    };
    report.solved = true;
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    let mut scratch = Scratch::new(function.vregs.len());
    for (index, block) in function.blocks.iter().enumerate() {
        let Some(entry) = solution.states.get(index).and_then(Option::as_ref) else {
            continue;
        };
        let Some(live) = solution.live.live_list.get(index) else {
            continue;
        };
        scratch.load(live, entry);
        for &reg in live {
            record_fact(&mut report.facts, reg, scratch.get(reg));
        }
        for instr in &block.instrs {
            match instr {
                MirInstr::Binary {
                    op, left, right, ..
                } => {
                    let first = scratch.get(*left);
                    let second = scratch.get(*right);
                    check_binary(
                        function,
                        index,
                        *op,
                        first,
                        second,
                        &mut report.issues,
                        &mut report.shift_sites,
                    );
                    transfer_instr(instr, &mut scratch, &types);
                }
                MirInstr::MulHigh { dest, left, right } => {
                    report.mul_high_sites += 1;
                    let fact = mul_high_fact(scratch.get(*left), scratch.get(*right));
                    scratch.set(*dest, fact);
                }
                MirInstr::Cast {
                    dest,
                    operand,
                    target,
                } => {
                    check_cast(function, index, scratch.get(*operand), target, &mut report.issues);
                    transfer_instr(instr, &mut scratch, &types);
                    record_fact(&mut report.facts, *dest, scratch.get(*dest));
                }
                _ => transfer_instr(instr, &mut scratch, &types),
            }
            if let Some(dest) = defined_vreg(instr) {
                record_fact(&mut report.facts, dest, scratch.get(dest));
            }
        }
        if let Some(MirTerminator::Branch { condition, .. }) = &block.terminator {
            record_fact(&mut report.facts, *condition, scratch.get(*condition));
        }
    }
    report.issues.sort();
    report.issues.dedup();
    report
}

pub fn audit_xray_program(program: &MirProgram) -> Vec<XrayIssue> {
    let mut issues = Vec::new();
    for function in &program.functions {
        if function.secret {
            continue;
        }
        issues.extend(xray_function(function).issues);
    }
    issues.sort();
    issues.dedup();
    issues
}
