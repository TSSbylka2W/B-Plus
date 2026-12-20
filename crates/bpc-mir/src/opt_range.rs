use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use bpc_parser::ast::{BinaryOp, UnaryOp};

pub const MIN_VALUE: i64 = i64::MIN;
pub const MAX_VALUE: i64 = i64::MAX;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Range {
    pub lo: i64,
    pub hi: i64,
}

impl Range {
    pub const fn top() -> Self {
        Self {
            lo: MIN_VALUE,
            hi: MAX_VALUE,
        }
    }

    pub const fn constant(value: i64) -> Self {
        Self {
            lo: value,
            hi: value,
        }
    }

    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
        }
    }

    #[must_use]
    pub fn widen(self, other: Self) -> Self {
        Self {
            lo: if other.lo < self.lo {
                MIN_VALUE
            } else {
                self.lo
            },
            hi: if other.hi > self.hi {
                MAX_VALUE
            } else {
                self.hi
            },
        }
    }
}

pub fn get(state: &[Range], reg: MirVReg) -> Range {
    state.get(reg.index()).copied().unwrap_or_else(Range::top)
}

pub fn set(state: &mut [Range], reg: MirVReg, range: Range) {
    if let Some(slot) = state.get_mut(reg.index()) {
        *slot = range;
    }
}

pub fn entry_state(function: &MirFunction) -> Vec<Range> {
    let mut state = vec![Range::top(); function.vregs.len()];
    for (param, hint) in function.params.iter().zip(&function.param_ranges) {
        if let Some((lo, hi)) = hint
            && lo <= hi
        {
            set(&mut state, *param, Range { lo: *lo, hi: *hi });
        }
    }
    state
}

pub fn nonnegative_positions(function: &MirFunction) -> Vec<Vec<Vec<bool>>> {
    let count = function.vregs.len();
    let states = crate::opt_bce::range_states(function);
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
                    let row = state.as_ref().map_or_else(
                        || vec![false; count],
                        |values| values.iter().map(|range| range.lo >= 0).collect(),
                    );
                    if let Some(values) = state.as_mut() {
                        transfer_instr(instr, values);
                    }
                    row
                })
                .collect()
        })
        .collect()
}

pub fn transfer_instr(instr: &MirInstr, state: &mut [Range]) {
    match instr {
        MirInstr::Const { dest, value } => {
            let range = match value {
                MirConst::Int(bits) => Range::constant(bits.cast_signed()),
                _ => Range::top(),
            };
            set(state, *dest, range);
        }
        MirInstr::Copy { dest, source } => {
            let range = get(state, *source);
            set(state, *dest, range);
        }
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => {
            let range = binary_range(*op, get(state, *left), get(state, *right));
            set(state, *dest, range);
        }
        MirInstr::Unary { dest, op, operand } => {
            let range = unary_range(*op, get(state, *operand));
            set(state, *dest, range);
        }
        MirInstr::Cast { dest, target, .. } => {
            let range = if matches!(target, bpc_typecheck::Ty::Bool) {
                Range { lo: 0, hi: 1 }
            } else {
                Range::top()
            };
            set(state, *dest, range);
        }
        MirInstr::VectorCompare { dest, .. } => set(state, *dest, Range { lo: 0, hi: 1 }),
        MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::LoadBe { dest, .. } => set(state, *dest, Range::top()),
        MirInstr::Load { dest, ty, .. } => {
            let range = if matches!(ty, bpc_typecheck::Ty::Bool) {
                Range { lo: 0, hi: 1 }
            } else {
                Range::top()
            };
            set(state, *dest, range);
        }
        MirInstr::Call { dest, .. } => {
            if let Some(dest) = dest {
                set(state, *dest, Range::top());
            }
        }
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::VectorBinary { .. }
        | MirInstr::VectorUnary { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. } => {}
    }
}

fn binary_range(op: BinaryOp, left: Range, right: Range) -> Range {
    match op {
        BinaryOp::Add => pair(left.lo.checked_add(right.lo), left.hi.checked_add(right.hi)),
        BinaryOp::Subtract => pair(left.lo.checked_sub(right.hi), left.hi.checked_sub(right.lo)),
        BinaryOp::Multiply => multiply_range(left, right),
        BinaryOp::Divide => divide_range(left, right),
        BinaryOp::Remainder => remainder_range(left, right),
        BinaryOp::BitAnd => bit_and_range(left, right),
        BinaryOp::ShiftRight => shift_right_range(left, right),
        BinaryOp::ShiftLeft => shift_left_range(left, right),
        BinaryOp::Equal
        | BinaryOp::NotEqual
        | BinaryOp::Less
        | BinaryOp::LessEqual
        | BinaryOp::Greater
        | BinaryOp::GreaterEqual
        | BinaryOp::LogicalAnd
        | BinaryOp::LogicalOr => Range { lo: 0, hi: 1 },
        _ => Range::top(),
    }
}

fn pair(lo: Option<i64>, hi: Option<i64>) -> Range {
    match (lo, hi) {
        (Some(low), Some(high)) if low <= high => Range { lo: low, hi: high },
        _ => Range::top(),
    }
}

fn multiply_range(left: Range, right: Range) -> Range {
    let products = [
        left.lo.checked_mul(right.lo),
        left.lo.checked_mul(right.hi),
        left.hi.checked_mul(right.lo),
        left.hi.checked_mul(right.hi),
    ];
    let mut lo = MAX_VALUE;
    let mut hi = MIN_VALUE;
    for product in products {
        let Some(value) = product else {
            return Range::top();
        };
        lo = lo.min(value);
        hi = hi.max(value);
    }
    Range { lo, hi }
}

fn divide_range(left: Range, right: Range) -> Range {
    if right.lo == right.hi && right.lo > 0 {
        return Range {
            lo: left.lo / right.lo,
            hi: left.hi / right.lo,
        };
    }
    Range::top()
}

fn shift_count(right: Range) -> Option<u32> {
    (right.lo == right.hi).then(|| u32::try_from(right.lo.cast_unsigned() & 63).unwrap_or(0))
}

fn shift_right_range(left: Range, right: Range) -> Range {
    let Some(count) = shift_count(right) else {
        return Range::top();
    };
    Range {
        lo: left.lo >> count,
        hi: left.hi >> count,
    }
}

fn shift_left_range(left: Range, right: Range) -> Range {
    let Some(count) = shift_count(right) else {
        return Range::top();
    };
    let Some(factor) = 1_i64.checked_shl(count) else {
        return if left.lo == 0 && left.hi == 0 {
            Range::constant(0)
        } else {
            Range::top()
        };
    };
    pair(left.lo.checked_mul(factor), left.hi.checked_mul(factor))
}

fn remainder_range(left: Range, right: Range) -> Range {
    if right.lo == right.hi && right.lo > 0 && left.lo >= 0 {
        return Range {
            lo: 0,
            hi: left.hi.min(right.lo - 1),
        };
    }
    if right.lo == right.hi && right.lo > 0 && left.hi <= 0 {
        return Range {
            lo: left.lo.max(-(right.lo - 1)),
            hi: 0,
        };
    }
    Range::top()
}

fn bit_and_range(left: Range, right: Range) -> Range {
    if left.lo == left.hi && left.lo >= 0 {
        return masked_range(left.lo, right);
    }
    if right.lo == right.hi && right.lo >= 0 {
        return masked_range(right.lo, left);
    }
    if left.lo >= 0 && right.lo >= 0 {
        return Range {
            lo: 0,
            hi: left.hi.min(right.hi),
        };
    }
    Range::top()
}

fn masked_range(mask: i64, other: Range) -> Range {
    let hi = if other.lo >= 0 {
        other.hi.min(mask)
    } else {
        mask
    };
    Range { lo: 0, hi }
}

fn unary_range(op: UnaryOp, operand: Range) -> Range {
    match op {
        UnaryOp::Negate => pair(operand.hi.checked_neg(), operand.lo.checked_neg()),
        UnaryOp::Not => Range { lo: 0, hi: 1 },
        _ => Range::top(),
    }
}
