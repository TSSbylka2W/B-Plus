use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirVRegInfo};
use crate::opt_range::{Range, get, transfer_instr};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

pub fn reduce_strength(function: &mut MirFunction) {
    let states = crate::opt_bce::range_states(function);
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    let base = function.vregs.len();
    let mut extra: Vec<MirVRegInfo> = Vec::new();
    for (block_index, block) in function.blocks.iter_mut().enumerate() {
        let Some(mut state) = states.get(block_index).cloned().flatten() else {
            continue;
        };
        let mut kept = Vec::with_capacity(block.instrs.len());
        for instr in block.instrs.drain(..) {
            let Some((constant, new_ty, replacement)) =
                plan(&instr, &state, &types, base.saturating_add(extra.len()))
            else {
                transfer_instr(&instr, &mut state);
                kept.push(instr);
                continue;
            };
            let new_reg = MirVReg::new(base.saturating_add(extra.len()));
            extra.push(MirVRegInfo {
                ty: new_ty,
                unique: false,
                disjoint: false,
            });
            if state.len() < base.saturating_add(extra.len()) {
                state.resize(base.saturating_add(extra.len()), Range::top());
            }
            let load = const_instr(new_reg, constant);
            transfer_instr(&load, &mut state);
            kept.push(load);
            transfer_instr(&replacement, &mut state);
            kept.push(replacement);
        }
        block.instrs = kept;
    }
    function.vregs.extend(extra);
}

fn const_instr(dest: MirVReg, value: u64) -> MirInstr {
    MirInstr::Const {
        dest,
        value: MirConst::Int(value),
    }
}

fn plan(
    instr: &MirInstr,
    state: &[Range],
    types: &[Ty],
    next_index: usize,
) -> Option<(u64, Ty, MirInstr)> {
    let MirInstr::Binary {
        dest,
        op,
        left,
        right,
    } = instr
    else {
        return None;
    };
    if !matches!(op, BinaryOp::Divide | BinaryOp::Remainder) {
        return None;
    }
    let ty = types.get(left.index())?.clone();
    let Ty::Int(kind) = ty else {
        return None;
    };
    if kind.bits() < 64 {
        return None;
    }
    let divisor = get(state, *right);
    if divisor.lo != divisor.hi || divisor.lo < 2 {
        return None;
    }
    let magnitude = divisor.lo.cast_unsigned();
    if !magnitude.is_power_of_two() {
        return None;
    }
    let dividend = get(state, *left);
    if dividend.lo < 0 || dividend.hi < dividend.lo {
        return None;
    }
    let shift = magnitude.trailing_zeros();
    let new_reg = MirVReg::new(next_index);
    if *op == BinaryOp::Divide {
        let rewritten = MirInstr::Binary {
            dest: *dest,
            op: BinaryOp::ShiftRight,
            left: *left,
            right: new_reg,
        };
        return Some((u64::from(shift), ty, rewritten));
    }
    let mask = magnitude.wrapping_sub(1);
    let rewritten = MirInstr::Binary {
        dest: *dest,
        op: BinaryOp::BitAnd,
        left: *left,
        right: new_reg,
    };
    Some((mask, ty, rewritten))
}
