use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt_range_ops::{binary_range, unary_range};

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
    position_ranges(function)
        .into_iter()
        .map(|block| {
            block
                .into_iter()
                .map(|row| row.into_iter().map(|range| range.lo >= 0).collect())
                .collect()
        })
        .collect()
}

pub fn position_ranges(function: &MirFunction) -> Vec<Vec<Vec<Range>>> {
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
                    let row = state
                        .as_ref()
                        .map_or_else(|| vec![Range::top(); count], Clone::clone);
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
        MirInstr::ScanEq { dest, .. } => set(
            state,
            *dest,
            Range {
                lo: 0,
                hi: i64::from(u32::MAX),
            },
        ),
        MirInstr::Select {
            dest,
            then_value,
            else_value,
            ..
        } => {
            let range = get(state, *then_value).union(get(state, *else_value));
            set(state, *dest, range);
        }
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
        | MirInstr::ShuffleLut { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => {}
    }
}
