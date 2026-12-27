use crate::error::BackendError;
use crate::ptx::flow_loops::Cfg;
use crate::ptx::ranges::{Range, arithmetic};
use crate::ptx::types::{int_kind, signed, vreg_ty};
use bpc_mir::{MirConst, MirFunction, MirInstr, MirVReg};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::{IntKind, Ty};

pub(crate) type State = Vec<Option<Range>>;

pub(crate) struct Flow {
    pub in_states: Vec<Option<State>>,
}

pub(crate) fn range(state: &State, vreg: MirVReg) -> Range {
    state
        .get(vreg.index())
        .and_then(|value| *value)
        .unwrap_or(Range::unknown())
}

pub(crate) fn set(state: &mut State, vreg: MirVReg, value: Range) {
    if let Some(slot) = state.get_mut(vreg.index()) {
        *slot = Some(value.clamp());
    }
}

pub(crate) fn integer_bounds(kind: IntKind) -> Range {
    let bits = kind.bits();
    if signed(kind) {
        let bound = 1_i128 << (bits - 1);
        Range::new(-bound, bound - 1)
    } else {
        Range::new(0, (1_i128 << bits) - 1)
    }
}

pub(crate) fn initial_state(function: &MirFunction) -> State {
    let mut state = vec![None; function.vregs.len()];
    for (position, param) in function.params.iter().enumerate() {
        let ty = vreg_ty(function, *param);
        match int_kind(&ty) {
            Some(_) => {
                let value = function
                    .param_ranges
                    .get(position)
                    .and_then(|range| *range)
                    .map_or_else(Range::unknown, |(lo, hi)| {
                        Range::new(i128::from(lo), i128::from(hi))
                    });
                set(&mut state, *param, value);
            }
            None if matches!(ty, Ty::Bool) => set(&mut state, *param, Range::new(0, 1)),
            None => {}
        }
    }
    state
}

pub(crate) fn join_into(target: &mut Option<State>, incoming: &State) -> bool {
    match target {
        None => {
            *target = Some(incoming.clone());
            true
        }
        Some(current) => {
            let before = current.clone();
            for (slot, value) in current.iter_mut().zip(incoming) {
                *slot = match (*slot, *value) {
                    (Some(left), Some(right)) => Some(left.hull(right)),
                    _ => None,
                };
            }
            *current != before
        }
    }
}

pub(crate) fn analyze(function: &MirFunction) -> Result<Flow, BackendError> {
    let cfg = Cfg::build(function);
    let count = function.blocks.len();
    let initial = initial_state(function);
    let mut out_states: Vec<Option<State>> = vec![None; count];
    let mut in_final: Vec<Option<State>> = vec![None; count];
    for component in &cfg.components {
        let cyclic = component.len() > 1
            || component
                .first()
                .is_some_and(|block| cfg.succs[*block].contains(block));
        if cyclic {
            crate::ptx::flow_loops::process_loop(
                function,
                &cfg,
                component,
                &initial,
                &mut in_final,
                &mut out_states,
            )?;
        } else {
            process_plain(
                function,
                &cfg,
                component,
                &initial,
                &mut in_final,
                &mut out_states,
            );
        }
    }
    Ok(Flow { in_states: in_final })
}

fn process_plain(
    function: &MirFunction,
    cfg: &Cfg,
    component: &[usize],
    initial: &State,
    in_final: &mut [Option<State>],
    out_states: &mut [Option<State>],
) {
    let Some(block) = component.first().copied() else {
        return;
    };
    let mut incoming = (block == function.entry.index()).then(|| initial.clone());
    for pred in &cfg.preds[block] {
        if let Some(out) = out_states[*pred].as_ref() {
            let edge = crate::ptx::flow_edges::edge_state(function, *pred, out, block);
            join_into(&mut incoming, &edge);
        }
    }
    let Some(state) = incoming else {
        return;
    };
    let out = transfer_block(function, &function.blocks[block], state.clone());
    in_final[block] = Some(state);
    out_states[block] = Some(out);
}

pub(crate) fn transfer_block(function: &MirFunction, block: &bpc_mir::MirBlock, mut state: State) -> State {
    for instr in &block.instrs {
        transfer_instr(function, &mut state, instr);
    }
    state
}

pub(crate) fn transfer_instr(function: &MirFunction, state: &mut State, instr: &MirInstr) {
    match instr {
        MirInstr::Const { dest, value } => {
            let value = const_range(&vreg_ty(function, *dest), value);
            set(state, *dest, value);
        }
        MirInstr::Copy { dest, source } => {
            let value = range(state, *source);
            set(state, *dest, value);
        }
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => {
            let result = binary_range(function, state, *dest, *op, *left, *right);
            set(state, *dest, result);
        }
        MirInstr::Unary { dest, op, operand } => {
            let input = range(state, *operand);
            let ty = vreg_ty(function, *dest);
            let result = match op {
                UnaryOp::Negate if int_kind(&ty).is_some() => Range::new(-input.hi, -input.lo),
                UnaryOp::Not | UnaryOp::BitNot if matches!(ty, Ty::Bool) => Range::new(0, 1),
                _ => Range::unknown(),
            };
            set(state, *dest, result);
        }
        MirInstr::Cast {
            dest,
            operand,
            target,
        } => {
            let source = range(state, *operand);
            let source_ty = vreg_ty(function, *operand);
            set(state, *dest, cast_range(source, &source_ty, target));
        }
        MirInstr::Select {
            dest,
            then_value,
            else_value,
            ..
        } => {
            let value = range(state, *then_value).hull(range(state, *else_value));
            set(state, *dest, value);
        }
        MirInstr::Load { dest, ty, .. } => {
            let value = load_range(ty);
            set(state, *dest, value);
        }
        MirInstr::BoundsCheck { .. } | MirInstr::VectorBinary { .. } | MirInstr::VectorUnary { .. } => {}
        _ => {}
    }
}

fn const_range(ty: &Ty, value: &MirConst) -> Range {
    match value {
        MirConst::Int(bits) => match int_kind(ty) {
            Some(kind) if signed(kind) => Range::exact(i128::from(*bits as i64)),
            Some(kind) if kind.bits() < 64 => Range::exact(i128::from(*bits)),
            Some(_) => {
                if *bits <= (1_u64 << 60) {
                    Range::exact(i128::from(*bits))
                } else {
                    Range::unknown()
                }
            }
            None if matches!(ty, Ty::Bool) => Range::exact(i128::from(*bits != 0)),
            None => Range::unknown(),
        },
        MirConst::Null => Range::exact(0),
        _ => match ty {
            Ty::Bool => Range::new(0, 1),
            _ => Range::unknown(),
        },
    }
}

fn binary_range(
    function: &MirFunction,
    state: &State,
    dest: MirVReg,
    op: BinaryOp,
    left: MirVReg,
    right: MirVReg,
) -> Range {
    if matches!(
        op,
        BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
            | BinaryOp::LogicalAnd
            | BinaryOp::LogicalOr
    ) {
        return Range::new(0, 1);
    }
    let ty = vreg_ty(function, dest);
    let Some(kind) = int_kind(&ty) else {
        return Range::unknown();
    };
    arithmetic(op, range(state, left), range(state, right), signed(kind))
        .unwrap_or_else(Range::unknown)
}

fn load_range(ty: &Ty) -> Range {
    match ty {
        Ty::Bool => Range::new(0, 1),
        Ty::Int(kind) => integer_bounds(*kind),
        _ => Range::unknown(),
    }
}

fn cast_range(source: Range, source_ty: &Ty, target: &Ty) -> Range {
    let Some(target_kind) = int_kind(target) else {
        return match target {
            Ty::Bool => Range::new(0, 1),
            _ => Range::unknown(),
        };
    };
    let target_bounds = integer_bounds(target_kind);
    match int_kind(source_ty) {
        Some(source_kind) => {
            if target_kind.bits() >= source_kind.bits() {
                if signed(target_kind) == signed(source_kind) || !signed(source_kind) {
                    source.intersect(target_bounds).unwrap_or(Range::unknown())
                } else {
                    source.intersect(target_bounds).unwrap_or(target_bounds)
                }
            } else if source.lo >= target_bounds.lo && source.hi <= target_bounds.hi {
                source
            } else {
                Range::unknown()
            }
        }
        None if matches!(source_ty, Ty::Bool) => Range::new(0, 1),
        None => Range::unknown(),
    }
}