use crate::ir::{MirConst, MirFunction, MirInstr, MirProgram};
use crate::opt_range::{MAX_VALUE, MIN_VALUE, Range, get, set, transfer_instr_slots};
use crate::opt_slot_range::SlotRanges;
use bpc_parser::ast::{BinaryOp, UnaryOp};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DryRunKind {
    DivideByZero,
    Bounds,
    Overflow,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DryRunFinding {
    pub function: String,
    pub block: usize,
    pub instr: usize,
    pub kind: DryRunKind,
    pub detail: String,
}

impl DryRunFinding {
    pub fn code(&self) -> &'static str {
        match self.kind {
            DryRunKind::DivideByZero => "DRY001",
            DryRunKind::Bounds => "DRY002",
            DryRunKind::Overflow => "DRY003",
        }
    }

    pub fn label(&self) -> &'static str {
        match self.kind {
            DryRunKind::DivideByZero => "divide by zero",
            DryRunKind::Bounds => "array bounds",
            DryRunKind::Overflow => "i64 overflow",
        }
    }
}

fn bounded(range: Range) -> bool {
    !(range.lo == MIN_VALUE && range.hi == MAX_VALUE)
}

fn outside(low: i128, high: i128) -> bool {
    low > i128::from(MAX_VALUE) || high < i128::from(MIN_VALUE)
}

fn overflow_add(left: Range, right: Range) -> bool {
    if !bounded(left) || !bounded(right) {
        return false;
    }
    outside(
        i128::from(left.lo) + i128::from(right.lo),
        i128::from(left.hi) + i128::from(right.hi),
    )
}

fn overflow_sub(left: Range, right: Range) -> bool {
    if !bounded(left) || !bounded(right) {
        return false;
    }
    outside(
        i128::from(left.lo) - i128::from(right.hi),
        i128::from(left.hi) - i128::from(right.lo),
    )
}

fn overflow_mul(left: Range, right: Range) -> bool {
    if !bounded(left) || !bounded(right) {
        return false;
    }
    let pairs = [
        (left.lo, right.lo),
        (left.lo, right.hi),
        (left.hi, right.lo),
        (left.hi, right.hi),
    ];
    let mut low = i128::MAX;
    let mut high = i128::MIN;
    for (first, second) in pairs {
        let product = i128::from(first) * i128::from(second);
        low = low.min(product);
        high = high.max(product);
    }
    outside(low, high)
}

fn overflow_shift(left: Range, right: Range) -> bool {
    if !bounded(left) || right.lo != right.hi {
        return false;
    }
    let count = u32::try_from(right.lo.cast_unsigned() & 63).unwrap_or(0);
    if count == 0 || (left.lo == 0 && left.hi == 0) {
        return false;
    }
    let factor = 1_i128 << count;
    outside(i128::from(left.lo) * factor, i128::from(left.hi) * factor)
}

fn overflow_unary(op: UnaryOp, operand: Range) -> bool {
    bounded(operand)
        && matches!(op, UnaryOp::Negate)
        && operand.lo == MIN_VALUE
        && operand.hi == MIN_VALUE
}

fn check_binary(
    op: BinaryOp,
    left: Range,
    right: Range,
    push: &mut impl FnMut(DryRunKind, String),
) {
    match op {
        BinaryOp::Divide | BinaryOp::Remainder => {
            if right.lo == 0 && right.hi == 0 {
                push(DryRunKind::DivideByZero, "divisor is zero".to_owned());
            }
            if op == BinaryOp::Divide
                && left.lo == MIN_VALUE
                && left.hi == MIN_VALUE
                && right.lo == -1
                && right.hi == -1
            {
                push(
                    DryRunKind::Overflow,
                    "i64::MIN / -1 overflows i64".to_owned(),
                );
            }
        }
        BinaryOp::Add if overflow_add(left, right) => push(
            DryRunKind::Overflow,
            format!(
                "add {}..{} + {}..{} overflows i64",
                left.lo, left.hi, right.lo, right.hi
            ),
        ),
        BinaryOp::Subtract if overflow_sub(left, right) => push(
            DryRunKind::Overflow,
            format!(
                "subtract {}..{} - {}..{} overflows i64",
                left.lo, left.hi, right.lo, right.hi
            ),
        ),
        BinaryOp::Multiply if overflow_mul(left, right) => push(
            DryRunKind::Overflow,
            format!(
                "multiply {}..{} * {}..{} overflows i64",
                left.lo, left.hi, right.lo, right.hi
            ),
        ),
        BinaryOp::ShiftLeft if overflow_shift(left, right) => push(
            DryRunKind::Overflow,
            format!(
                "shift {}..{} << {} overflows i64",
                left.lo, left.hi, right.lo
            ),
        ),
        _ => {}
    }
}

fn check_instr(
    function: &MirFunction,
    block: usize,
    position: usize,
    instr: &MirInstr,
    state: &[Range],
    consts: &[Option<i64>],
    findings: &mut Vec<DryRunFinding>,
) {
    let mut push = |kind: DryRunKind, detail: String| {
        findings.push(DryRunFinding {
            function: function.name.clone(),
            block,
            instr: position,
            kind,
            detail,
        });
    };
    match instr {
        MirInstr::Binary {
            op, left, right, ..
        } => check_binary(*op, get(state, *left), get(state, *right), &mut push),
        MirInstr::Unary { op, operand, .. } => {
            let range = get(state, *operand);
            let literal_min = consts.get(operand.index()).copied().flatten() == Some(MIN_VALUE);
            if !literal_min && overflow_unary(*op, range) {
                push(
                    DryRunKind::Overflow,
                    format!("unary negate of {} overflows i64", range.lo),
                );
            }
        }
        MirInstr::BoundsCheck { index, length } => {
            let idx = get(state, *index);
            let len = get(state, *length);
            if idx.hi < 0 || idx.lo >= len.hi {
                push(
                    DryRunKind::Bounds,
                    format!(
                        "index {}..{} outside length {}..{}",
                        idx.lo, idx.hi, len.lo, len.hi
                    ),
                );
            }
        }
        _ => {}
    }
}

fn function_consts(function: &MirFunction) -> Vec<Option<i64>> {
    let mut consts = vec![None; function.vregs.len()];
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::Const {
                dest,
                value: MirConst::Int(bits),
            } = instr
                && let Some(slot) = consts.get_mut(dest.index())
            {
                *slot = Some(bits.cast_signed());
            }
        }
    }
    loop {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                if let MirInstr::Copy { dest, source } = instr {
                    let source_const = consts.get(source.index()).copied().flatten();
                    if source_const.is_some()
                        && let Some(slot) = consts.get_mut(dest.index())
                        && slot.is_none()
                    {
                        *slot = source_const;
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    consts
}

fn preserve_literal_min(instr: &MirInstr, state: &mut [Range], consts: &[Option<i64>]) {
    let MirInstr::Unary {
        dest,
        op: UnaryOp::Negate,
        operand,
    } = instr
    else {
        return;
    };
    if consts.get(operand.index()).copied().flatten() == Some(MIN_VALUE) {
        set(state, *dest, Range::constant(MIN_VALUE));
    }
}

pub fn dry_run_findings(program: &MirProgram) -> Vec<DryRunFinding> {
    let mut findings = Vec::new();
    for function in &program.functions {
        let slots = SlotRanges::build(function);
        let consts = function_consts(function);
        let states = crate::opt_bce::range_states_with(function, None);
        for (block_index, block) in function.blocks.iter().enumerate() {
            let Some(mut state) = states.get(block_index).cloned().flatten() else {
                continue;
            };
            for (position, instr) in block.instrs.iter().enumerate() {
                check_instr(
                    function,
                    block_index,
                    position,
                    instr,
                    &state,
                    &consts,
                    &mut findings,
                );
                transfer_instr_slots(instr, &mut state, None, Some(&slots));
                preserve_literal_min(instr, &mut state, &consts);
            }
        }
    }
    findings
}
