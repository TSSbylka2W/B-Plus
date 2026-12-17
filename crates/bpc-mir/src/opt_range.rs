use crate::ids::MirVReg;
use crate::ir::{MirConst, MirInstr};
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

    pub fn union(self, other: Self) -> Self {
        Self {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
        }
    }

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
        MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Load { dest, .. }
        | MirInstr::LoadBe { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. } => set(state, *dest, Range::top()),
        MirInstr::Call { dest, .. } => {
            if let Some(dest) = dest {
                set(state, *dest, Range::top());
            }
        }
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. } => {}
    }
}

fn binary_range(op: BinaryOp, left: Range, right: Range) -> Range {
    match op {
        BinaryOp::Add => pair(left.lo.checked_add(right.lo), left.hi.checked_add(right.hi)),
        BinaryOp::Subtract => pair(left.lo.checked_sub(right.hi), left.hi.checked_sub(right.lo)),
        BinaryOp::Multiply => multiply_range(left, right),
        BinaryOp::Remainder => remainder_range(left, right),
        BinaryOp::BitAnd => bit_and_range(left, right),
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

fn remainder_range(left: Range, right: Range) -> Range {
    if right.lo == right.hi && right.lo > 0 && left.lo >= 0 {
        return Range {
            lo: 0,
            hi: left.hi.min(right.lo - 1),
        };
    }
    Range::top()
}

fn bit_and_range(left: Range, right: Range) -> Range {
    if left.lo >= 0 && right.lo >= 0 {
        return Range {
            lo: 0,
            hi: left.hi.min(right.hi),
        };
    }
    Range::top()
}

fn unary_range(op: UnaryOp, operand: Range) -> Range {
    match op {
        UnaryOp::Negate => pair(operand.hi.checked_neg(), operand.lo.checked_neg()),
        UnaryOp::Not => Range { lo: 0, hi: 1 },
        _ => Range::top(),
    }
}
