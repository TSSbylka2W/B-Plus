use crate::ids::{MirSlotId, MirVReg};
use crate::ir::MirFunction;
use crate::opt_vectorize_emit::{
    emit_lane_stores, emit_word_stores, fresh_vec_slot, normalize, pattern_for,
};
use crate::opt_vectorize_state::{BodyCtx, BodyState, SplatKey};
use bpc_typecheck::{IntKind, Ty};

#[derive(Clone, Copy, Debug)]
pub enum ScalarValue {
    Const(u64),
    Reg(MirVReg),
}

pub fn resolve_scalar(
    state: &BodyState,
    ctx: &BodyCtx<'_>,
    operand: MirVReg,
) -> Result<ScalarValue, &'static str> {
    if let Some(mapped) = state.mapped.get(&operand).copied() {
        if let Some(value) = ctx.facts.constant(operand) {
            return Ok(ScalarValue::Const(value));
        }
        return Ok(ScalarValue::Reg(mapped));
    }
    if let Some(value) = ctx.facts.constant(operand) {
        return Ok(ScalarValue::Const(value));
    }
    if operand == ctx.shape.index || state.body_defs.contains(&operand) {
        return Err("scalar_varying");
    }
    if ctx.header_defined.contains(&operand) {
        return ctx
            .header_map
            .get(&operand)
            .copied()
            .map(ScalarValue::Reg)
            .ok_or("header_unsupported");
    }
    Ok(ScalarValue::Reg(operand))
}

fn check_kind(function: &MirFunction, reg: MirVReg, kind: IntKind) -> Result<(), &'static str> {
    let Some(info) = function.vregs.get(reg.index()) else {
        return Err("unsupported_type");
    };
    match &info.ty {
        Ty::Int(existing) if existing.is_big_endian() => Err("unsupported_type"),
        Ty::Int(existing) if *existing == kind => Ok(()),
        Ty::Int(_) => Err("mixed_types"),
        _ => Err("unsupported_type"),
    }
}

pub fn materialize_splat(
    function: &mut MirFunction,
    state: &mut BodyState,
    ctx: &BodyCtx<'_>,
    kind: IntKind,
    operand: MirVReg,
) -> Result<MirSlotId, &'static str> {
    check_kind(function, operand, kind)?;
    let scalar = resolve_scalar(state, ctx, operand)?;
    if let ScalarValue::Reg(reg) = scalar {
        check_kind(function, reg, kind)?;
    }
    let key = match scalar {
        ScalarValue::Const(value) => SplatKey::Const(normalize(value, kind), kind),
        ScalarValue::Reg(reg) => SplatKey::Reg(reg, kind),
    };
    if let Some(slot) = state.splats.get(&key).copied() {
        return Ok(slot);
    }
    let slot = fresh_vec_slot(function);
    state.splats.insert(key, slot);
    match scalar {
        ScalarValue::Const(value) => {
            let pattern = pattern_for(value, kind);
            emit_word_stores(function, &mut state.preheader, slot, pattern);
        }
        ScalarValue::Reg(reg) => {
            emit_lane_stores(function, &mut state.preheader, slot, kind, reg);
        }
    }
    Ok(slot)
}

pub fn ensure_vector_operand(
    function: &mut MirFunction,
    state: &mut BodyState,
    ctx: &BodyCtx<'_>,
    operand: MirVReg,
    kind: IntKind,
) -> Result<MirSlotId, &'static str> {
    if let Some(value) = state.vecs.get(&operand).copied() {
        if value.kind != kind {
            return Err("mixed_types");
        }
        return Ok(value.slot);
    }
    materialize_splat(function, state, ctx, kind, operand)
}
