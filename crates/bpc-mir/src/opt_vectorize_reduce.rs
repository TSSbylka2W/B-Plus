use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_stream_fusion_ops::instr_dest;
use crate::opt_vectorize_emit::{
    fresh_vec_slot, push_slot_addr, read_operands, record_kind, vector_ty,
};
use crate::opt_vectorize_splat::materialize_splat;
use crate::opt_vectorize_state::{BodyCtx, BodyState, LoopShape, Reduction};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

fn supported_op(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Add | BinaryOp::Subtract | BinaryOp::BitXor | BinaryOp::BitAnd | BinaryOp::BitOr
    )
}

fn reduction_val(acc: MirVReg, op: BinaryOp, left: MirVReg, right: MirVReg) -> Option<MirVReg> {
    if op == BinaryOp::Subtract {
        if left == acc && right != acc {
            return Some(right);
        }
        return None;
    }
    if left == acc && right != acc {
        return Some(right);
    }
    if right == acc && left != acc {
        return Some(left);
    }
    None
}

fn defined_outside_body(function: &MirFunction, shape: &LoopShape, reg: MirVReg) -> bool {
    if function.params.contains(&reg) {
        return true;
    }
    for (index, block) in function.blocks.iter().enumerate() {
        if index == shape.body || index == shape.header {
            continue;
        }
        if block
            .instrs
            .iter()
            .any(|instr| instr_dest(instr) == Some(reg))
        {
            return true;
        }
    }
    false
}

fn body_counts(function: &MirFunction, shape: &LoopShape, acc: MirVReg) -> (usize, usize) {
    let Some(block) = function.blocks.get(shape.body) else {
        return (0, 0);
    };
    let defs = block
        .instrs
        .iter()
        .filter(|instr| instr_dest(instr) == Some(acc))
        .count();
    let reads = block
        .instrs
        .iter()
        .map(|instr| {
            read_operands(instr)
                .iter()
                .filter(|value| **value == acc)
                .count()
        })
        .sum();
    (defs, reads)
}

fn acc_kind(function: &MirFunction, acc: MirVReg) -> Result<IntKind, &'static str> {
    match function.vregs.get(acc.index()).map(|info| &info.ty) {
        Some(Ty::Int(kind)) if !kind.is_big_endian() => Ok(*kind),
        _ => Err("unsupported_type"),
    }
}

fn emit_reduction_op(
    function: &mut MirFunction,
    state: &mut BodyState,
    ctx: &BodyCtx<'_>,
    spec: &Reduction,
    val: MirVReg,
) -> Result<(), &'static str> {
    let value_slot = if let Some(existing) = state.vecs.get(&val).copied() {
        if existing.kind != spec.kind {
            return Err("mixed_types");
        }
        existing.slot
    } else {
        materialize_splat(function, state, ctx, spec.kind, val)?
    };
    let right_addr = push_slot_addr(function, &mut state.vector_body, value_slot);
    let dest_addr = push_slot_addr(function, &mut state.vector_body, spec.acc_slot);
    let left_addr = push_slot_addr(function, &mut state.vector_body, spec.acc_slot);
    state.vector_body.push(MirInstr::VectorBinary {
        dest: dest_addr,
        op: spec.fold_op,
        left: left_addr,
        right: right_addr,
        ty: vector_ty(spec.kind),
    });
    Ok(())
}

pub fn try_reduce(
    function: &mut MirFunction,
    state: &mut BodyState,
    ctx: &BodyCtx<'_>,
    pos: usize,
    instr: &MirInstr,
) -> Result<bool, &'static str> {
    let MirInstr::Binary {
        dest: acc,
        op,
        left,
        right,
    } = instr
    else {
        return Ok(false);
    };
    if !supported_op(*op) {
        return Ok(false);
    }
    let Some(val) = reduction_val(*acc, *op, *left, *right) else {
        return Ok(false);
    };
    if *acc == ctx.shape.index || ctx.header_defined.contains(acc) {
        return Ok(false);
    }
    if !defined_outside_body(function, ctx.shape, *acc) {
        return Ok(false);
    }
    let (defs, reads) = body_counts(function, ctx.shape, *acc);
    if defs != 1 || reads != 1 {
        return Ok(false);
    }
    let kind = acc_kind(function, *acc)?;
    record_kind(state, kind)?;
    let fold_op = if *op == BinaryOp::Subtract {
        BinaryOp::Add
    } else {
        *op
    };
    let acc_slot = fresh_vec_slot(function);
    let spec = Reduction {
        acc: *acc,
        op: *op,
        fold_op,
        kind,
        acc_slot,
    };
    let reduction_index = state.reductions.len();
    state.reductions.push(spec);
    state.reduction_positions.insert(pos, reduction_index);
    emit_reduction_op(function, state, ctx, &spec, val)?;
    Ok(true)
}
