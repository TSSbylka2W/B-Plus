use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_range::{CallContext, MAX_VALUE, MIN_VALUE, Range, get, transfer_instr_with};
use bpc_parser::ast::BinaryOp;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InstrFacts {
    pub nsw: bool,
    pub nuw: bool,
    pub range: Option<Range>,
}

pub fn range_facts(function: &MirFunction) -> Vec<Vec<InstrFacts>> {
    range_facts_with(function, None)
}

pub fn range_facts_with(
    function: &MirFunction,
    calls: Option<&CallContext<'_>>,
) -> Vec<Vec<InstrFacts>> {
    let states = crate::opt_bce::range_states_with(function, calls);
    let total = function.total;
    function
        .blocks
        .iter()
        .enumerate()
        .map(|(block_index, block)| {
            let mut state = states.get(block_index).cloned().flatten();
            block
                .instrs
                .iter()
                .map(|instr| {
                    let before = state.clone();
                    if let Some(values) = state.as_mut() {
                        transfer_instr_with(instr, values, calls);
                    }
                    facts_for(instr, before.as_deref(), state.as_deref(), total)
                })
                .collect()
        })
        .collect()
}

fn facts_for(
    instr: &MirInstr,
    before: Option<&[Range]>,
    after: Option<&[Range]>,
    total: bool,
) -> InstrFacts {
    let (nsw, nuw) = flags_for(instr, before, total);
    let range = destination(instr).and_then(|dest| {
        let values = after?;
        let range = get(values, dest);
        (range != Range::top()).then_some(range)
    });
    InstrFacts { nsw, nuw, range }
}

fn flags_for(instr: &MirInstr, before: Option<&[Range]>, total: bool) -> (bool, bool) {
    let MirInstr::Binary {
        op, left, right, ..
    } = instr
    else {
        return (false, false);
    };
    if !matches!(
        op,
        BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::ShiftLeft
    ) {
        return (false, false);
    }
    if total {
        return (true, true);
    }
    let Some(state) = before else {
        return (false, false);
    };
    let left = get(state, *left);
    let right = get(state, *right);
    match op {
        BinaryOp::Add => add_flags(left, right),
        BinaryOp::Subtract => subtract_flags(left, right),
        BinaryOp::Multiply => multiply_flags(left, right),
        BinaryOp::ShiftLeft => shift_flags(left, right),
        _ => (false, false),
    }
}

fn in_signed(value: i128) -> bool {
    value >= i128::from(MIN_VALUE) && value <= i128::from(MAX_VALUE)
}

fn add_flags(left: Range, right: Range) -> (bool, bool) {
    let lo = i128::from(left.lo) + i128::from(right.lo);
    let hi = i128::from(left.hi) + i128::from(right.hi);
    let nsw = in_signed(lo) && in_signed(hi);
    let nuw = left.lo >= 0 && right.lo >= 0 && in_signed(hi);
    (nsw, nuw)
}

fn subtract_flags(left: Range, right: Range) -> (bool, bool) {
    let lo = i128::from(left.lo) - i128::from(right.hi);
    let hi = i128::from(left.hi) - i128::from(right.lo);
    let nsw = in_signed(lo) && in_signed(hi);
    let nuw = left.lo >= right.hi && left.hi >= right.lo && hi >= 0;
    (nsw, nuw)
}

fn multiply_flags(left: Range, right: Range) -> (bool, bool) {
    let products = [
        i128::from(left.lo) * i128::from(right.lo),
        i128::from(left.lo) * i128::from(right.hi),
        i128::from(left.hi) * i128::from(right.lo),
        i128::from(left.hi) * i128::from(right.hi),
    ];
    let nsw = products.iter().all(|value| in_signed(*value));
    let nuw = left.lo >= 0
        && right.lo >= 0
        && products.iter().all(|value| *value <= i128::from(MAX_VALUE));
    (nsw, nuw)
}

fn shift_flags(left: Range, right: Range) -> (bool, bool) {
    if right.lo != right.hi || !(0..64).contains(&right.lo) {
        return (false, false);
    }
    let factor = 1_i128 << right.lo;
    let low = i128::from(left.lo) * factor;
    let high = i128::from(left.hi) * factor;
    let nsw = in_signed(low) && in_signed(high);
    let nuw = left.lo >= 0 && high <= i128::from(MAX_VALUE);
    (nsw, nuw)
}

fn destination(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::MulHigh { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Load { dest, .. }
        | MirInstr::LoadBe { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::VectorCompare { dest, .. }
        | MirInstr::ScanEq { dest, .. }
        | MirInstr::Select { dest, .. } => Some(*dest),
        MirInstr::Call { dest, .. } => *dest,
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::VectorBinary { .. }
        | MirInstr::VectorSimd { .. }
        | MirInstr::VectorUnary { .. }
        | MirInstr::ShuffleLut { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => None,
    }
}
