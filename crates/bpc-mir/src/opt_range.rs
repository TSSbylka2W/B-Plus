use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt_range_ops::{binary_range, unary_range};
use crate::opt_slot_range::SlotRanges;
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::HashMap;

pub struct CallContext<'a> {
    pub callees: &'a HashMap<MirVReg, FunctionId>,
    pub returns: &'a HashMap<FunctionId, (i64, i64)>,
    pub builtins: &'a HashMap<FunctionId, BuiltinFunction>,
}

pub const MIN_VALUE: i64 = i64::MIN;
pub const MAX_VALUE: i64 = i64::MAX;
const MAX_DENSE_CELLS: usize = 2_000_000;
const MAX_POSITION_CELLS: usize = 4_000_000;

pub fn dense_states_allowed(function: &MirFunction) -> bool {
    let count = function.vregs.len();
    let blocks = function.blocks.len();
    if count == 0 || blocks == 0 {
        return true;
    }
    count.saturating_mul(blocks) <= MAX_DENSE_CELLS
}

fn position_cells_allowed(function: &MirFunction) -> bool {
    let count = function.vregs.len();
    let instrs: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    if count == 0 || instrs == 0 {
        return true;
    }
    count.saturating_mul(instrs) <= MAX_POSITION_CELLS
}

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
    position_ranges_with(function, None)
}

pub fn position_ranges_with(
    function: &MirFunction,
    calls: Option<&CallContext<'_>>,
) -> Vec<Vec<Vec<Range>>> {
    let count = function.vregs.len();
    if !position_cells_allowed(function) {
        return vec![Vec::new(); function.blocks.len()];
    }
    let states = crate::opt_bce::range_states_with(function, calls);
    if states.iter().all(Option::is_none) {
        return vec![Vec::new(); function.blocks.len()];
    }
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
                        transfer_instr_with(instr, values, calls);
                    }
                    row
                })
                .collect()
        })
        .collect()
}

pub fn transfer_instr(instr: &MirInstr, state: &mut [Range]) {
    transfer_instr_with(instr, state, None);
}

pub fn transfer_instr_with(instr: &MirInstr, state: &mut [Range], calls: Option<&CallContext<'_>>) {
    transfer_instr_slots(instr, state, calls, None);
}

pub fn transfer_instr_slots(
    instr: &MirInstr,
    state: &mut [Range],
    calls: Option<&CallContext<'_>>,
    slots: Option<&SlotRanges>,
) {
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
        MirInstr::MulHigh { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::LoadBe { dest, .. } => set(state, *dest, Range::top()),
        MirInstr::Load { dest, address, ty } => {
            let range = if matches!(ty, bpc_typecheck::Ty::Bool) {
                Range { lo: 0, hi: 1 }
            } else {
                slots
                    .and_then(|slots| slots.load_range(*address))
                    .unwrap_or_else(Range::top)
            };
            set(state, *dest, range);
        }
        MirInstr::Call {
            dest, callee, args, ..
        } => {
            if let Some(dest) = dest {
                let range = calls.map_or_else(Range::top, |context| {
                    call_result_range(context, state, *callee, args)
                });
                set(state, *dest, range);
            }
        }
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::VectorBinary { .. }
        | MirInstr::VectorSimd { .. }
        | MirInstr::VectorUnary { .. }
        | MirInstr::ShuffleLut { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => {}
    }
}

fn call_result_range(
    context: &CallContext<'_>,
    state: &[Range],
    callee: MirVReg,
    args: &[MirVReg],
) -> Range {
    let Some(id) = context.callees.get(&callee).copied() else {
        return Range::top();
    };
    if let Some(kind) = context.builtins.get(&id).copied() {
        return builtin_result_range(kind, state, args);
    }
    match context.returns.get(&id).copied() {
        Some((lo, hi)) if lo <= hi => Range { lo, hi },
        _ => Range::top(),
    }
}

fn builtin_result_range(kind: BuiltinFunction, state: &[Range], args: &[MirVReg]) -> Range {
    match kind {
        BuiltinFunction::MemReadU8 => {
            let offset_nonnegative = args.get(1).is_some_and(|reg| get(state, *reg).lo >= 0);
            if offset_nonnegative {
                Range { lo: 0, hi: 255 }
            } else {
                Range { lo: -1, hi: 255 }
            }
        }
        BuiltinFunction::MemWriteU8 | BuiltinFunction::MemWriteI64 => Range { lo: -1, hi: 0 },
        _ => Range::top(),
    }
}
