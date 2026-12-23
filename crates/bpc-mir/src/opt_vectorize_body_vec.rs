use crate::ir::{MirFunction, MirInstr};
use crate::opt_vectorize_emit::{
    fresh_vec_slot, push_slot_addr, read_operands, record_kind, vector_ty,
};
use crate::opt_vectorize_reduce::try_reduce;
use crate::opt_vectorize_splat::ensure_vector_operand;
use crate::opt_vectorize_state::{BodyCtx, BodyState, VecVal};
use bpc_parser::ast::BinaryOp;

fn supported_op(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Add | BinaryOp::Subtract | BinaryOp::BitXor | BinaryOp::BitAnd | BinaryOp::BitOr
    )
}

pub fn copy_vector(state: &mut BodyState, instr: &MirInstr) -> bool {
    let MirInstr::Copy { dest, source } = instr else {
        return false;
    };
    let Some(value) = state.vecs.get(source).copied() else {
        return false;
    };
    state.vecs.insert(*dest, value);
    true
}

pub fn vector_operand(state: &BodyState, instr: &MirInstr) -> bool {
    read_operands(instr)
        .into_iter()
        .any(|operand| state.vecs.contains_key(&operand))
}

pub fn handle_binary(
    function: &mut MirFunction,
    state: &mut BodyState,
    ctx: &BodyCtx<'_>,
    pos: usize,
    instr: &MirInstr,
) -> Result<bool, &'static str> {
    if try_reduce(function, state, ctx, pos, instr)? {
        return Ok(true);
    }
    try_vector_binary(function, state, ctx, instr)
}

fn try_vector_binary(
    function: &mut MirFunction,
    state: &mut BodyState,
    ctx: &BodyCtx<'_>,
    instr: &MirInstr,
) -> Result<bool, &'static str> {
    let MirInstr::Binary {
        dest,
        op,
        left,
        right,
    } = instr
    else {
        return Ok(false);
    };
    let left_vec = state.vecs.get(left).copied();
    let right_vec = state.vecs.get(right).copied();
    if left_vec.is_none() && right_vec.is_none() {
        return Ok(false);
    }
    if !supported_op(*op) {
        return Err("unsupported_op");
    }
    let kind = match (left_vec, right_vec) {
        (Some(first), Some(second)) if first.kind != second.kind => {
            return Err("mixed_types");
        }
        (Some(first), _) => first.kind,
        (None, Some(second)) => second.kind,
        (None, None) => return Ok(false),
    };
    record_kind(state, kind)?;
    let left_slot = ensure_vector_operand(function, state, ctx, *left, kind)?;
    let right_slot = ensure_vector_operand(function, state, ctx, *right, kind)?;
    let result_slot = fresh_vec_slot(function);
    let dest_addr = push_slot_addr(function, &mut state.vector_body, result_slot);
    let left_addr = push_slot_addr(function, &mut state.vector_body, left_slot);
    let right_addr = push_slot_addr(function, &mut state.vector_body, right_slot);
    state.vector_body.push(MirInstr::VectorBinary {
        dest: dest_addr,
        op: *op,
        left: left_addr,
        right: right_addr,
        ty: vector_ty(kind),
    });
    state.vecs.insert(
        *dest,
        VecVal {
            slot: result_slot,
            kind,
        },
    );
    Ok(true)
}
