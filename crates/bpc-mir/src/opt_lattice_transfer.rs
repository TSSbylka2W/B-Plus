use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt_lattice::Fact;
use crate::opt_lattice_ops::{binary_fact, bool_fact, unary_fact};
use bpc_typecheck::{IntKind, Ty};

pub fn supported_type(ty: &Ty) -> bool {
    matches!(ty, Ty::Bool | Ty::Int(IntKind::I64 | IntKind::U64))
}

pub fn get(state: &[Fact], reg: MirVReg) -> Fact {
    state.get(reg.index()).copied().unwrap_or_else(Fact::top)
}

pub fn set(state: &mut [Fact], reg: MirVReg, fact: Fact) {
    if let Some(slot) = state.get_mut(reg.index()) {
        *slot = fact;
    }
}

pub fn entry_state(function: &MirFunction, types: &[Ty]) -> Vec<Fact> {
    let mut state = vec![Fact::top(); function.vregs.len()];
    for (param, hint) in function.params.iter().zip(&function.param_ranges) {
        if let Some((lo, hi)) = hint
            && lo <= hi
            && types.get(param.index()).is_some_and(supported_type)
        {
            set(
                &mut state,
                *param,
                Fact::from_range(crate::opt_range::Range { lo: *lo, hi: *hi }),
            );
        }
    }
    state
}

pub fn transfer_instr(instr: &MirInstr, state: &mut [Fact], types: &[Ty]) {
    match instr {
        MirInstr::Const { dest, value } => {
            let fact = if types.get(dest.index()).is_some_and(supported_type) {
                match value {
                    MirConst::Int(bits) => Fact::constant_bits(*bits),
                    _ => Fact::top(),
                }
            } else {
                Fact::top()
            };
            set(state, *dest, fact);
        }
        MirInstr::Copy { dest, source } => {
            let fact = if types.get(dest.index()).is_some_and(supported_type) {
                get(state, *source)
            } else {
                Fact::top()
            };
            set(state, *dest, fact);
        }
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => {
            let fact = if types.get(dest.index()).is_some_and(supported_type) {
                binary_fact(*op, get(state, *left), get(state, *right), left == right)
            } else {
                Fact::top()
            };
            set(state, *dest, fact);
        }
        MirInstr::Unary { dest, op, operand } => {
            let fact = if types.get(dest.index()).is_some_and(supported_type) {
                unary_fact(*op, get(state, *operand))
            } else {
                Fact::top()
            };
            set(state, *dest, fact);
        }
        MirInstr::Cast {
            dest,
            operand,
            target,
        } => set(state, *dest, cast_fact(target, *operand, state)),
        MirInstr::VectorCompare { dest, .. } => set(state, *dest, bool_fact()),
        MirInstr::ScanEq { dest, .. } => {
            let range = crate::opt_range::Range {
                lo: 0,
                hi: i64::from(u32::MAX),
            };
            set(state, *dest, Fact::from_range(range));
        }
        MirInstr::Select {
            dest,
            then_value,
            else_value,
            ..
        } => {
            let fact = get(state, *then_value).join(get(state, *else_value));
            set(state, *dest, fact);
        }
        MirInstr::Load { dest, ty, .. } => {
            let fact = if matches!(ty, Ty::Bool) {
                bool_fact()
            } else {
                Fact::top()
            };
            set(state, *dest, fact);
        }
        MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::LoadBe { dest, .. }
        | MirInstr::VectorBinary { dest, .. }
        | MirInstr::VectorSimd { dest, .. }
        | MirInstr::VectorUnary { dest, .. }
        | MirInstr::ShuffleLut { dest, .. } => set(state, *dest, Fact::top()),
        MirInstr::Call { dest, .. } => {
            if let Some(dest) = dest {
                set(state, *dest, Fact::top());
            }
        }
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => {}
    }
}

fn cast_fact(target: &Ty, operand: MirVReg, state: &[Fact]) -> Fact {
    if !matches!(target, Ty::Bool) {
        return Fact::top();
    }
    let source = get(state, operand);
    source
        .truth()
        .map_or_else(bool_fact, |value| Fact::constant_bits(u64::from(value)))
}
