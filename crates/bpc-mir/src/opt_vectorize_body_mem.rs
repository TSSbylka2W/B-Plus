use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_memory_pack_addr::AddrInfo;
use crate::opt_vectorize_body::hoist_instr;
use crate::opt_vectorize_emit::{
    fresh_addr, fresh_vec_slot, non_be_int, push_slot_addr, record_kind,
};
use crate::opt_vectorize_splat::materialize_splat;
use crate::opt_vectorize_state::{
    BodyCtx, BodyState, IndexedAddr, LoopShape, MemoryEffects, VecVal,
};
use bpc_typecheck::{IntKind, Ty};

pub fn analyze_effects(
    function: &MirFunction,
    shape: &LoopShape,
    addrinfo: &AddrInfo,
) -> MemoryEffects {
    let mut effects = MemoryEffects::default();
    let Some(block) = function.blocks.get(shape.body) else {
        return effects;
    };
    for instr in &block.instrs {
        match instr {
            MirInstr::Store { address, .. }
            | MirInstr::StoreBe { address, .. }
            | MirInstr::Zero { address, .. } => {
                record_write(*address, addrinfo, &mut effects);
            }
            MirInstr::MemCopy { dest, .. } => {
                record_write(*dest, addrinfo, &mut effects);
            }
            MirInstr::Call {
                sret: Some(address),
                ..
            } => record_write(*address, addrinfo, &mut effects),
            _ => {}
        }
    }
    effects
}

fn record_write(address: MirVReg, addrinfo: &AddrInfo, effects: &mut MemoryEffects) {
    match addrinfo.slot(address) {
        Some(slot) => {
            effects.slot_writes.insert(slot);
        }
        None => effects.pointer_write = true,
    }
}

fn memory_kind(ty: &Ty) -> Result<IntKind, &'static str> {
    non_be_int(ty).ok_or("unsupported_type")
}

fn explicit_kind(kind: IntKind) -> Result<IntKind, &'static str> {
    if kind.is_big_endian() {
        Err("unsupported_type")
    } else {
        Ok(kind)
    }
}

fn check_scale(scale: u32, kind: IntKind) -> Result<(), &'static str> {
    let expected = u32::try_from(kind.size()).unwrap_or(0);
    if scale == expected {
        Ok(())
    } else {
        Err("mixed_types")
    }
}

fn consume_indexed(address: MirVReg, state: &mut BodyState) -> Option<IndexedAddr> {
    let meta = state.indexed.get(&address).copied()?;
    if let Some(entry) = state.indexed.get_mut(&address) {
        entry.used = true;
    }
    Some(meta)
}

fn load_kind(instr: &MirInstr) -> Result<IntKind, &'static str> {
    match instr {
        MirInstr::Load { ty, .. } => memory_kind(ty),
        MirInstr::LoadBe { kind, .. } => explicit_kind(*kind),
        _ => Err("unsupported_op"),
    }
}

fn store_kind(instr: &MirInstr) -> Result<IntKind, &'static str> {
    match instr {
        MirInstr::Store { ty, .. } => memory_kind(ty),
        MirInstr::StoreBe { kind, .. } => explicit_kind(*kind),
        _ => Err("unsupported_op"),
    }
}

fn load_parts(instr: &MirInstr) -> Option<(MirVReg, MirVReg)> {
    match instr {
        MirInstr::Load { dest, address, .. } | MirInstr::LoadBe { dest, address, .. } => {
            Some((*dest, *address))
        }
        _ => None,
    }
}

fn store_parts(instr: &MirInstr) -> Option<(MirVReg, MirVReg)> {
    match instr {
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            Some((*address, *value))
        }
        _ => None,
    }
}

pub fn handle_load(
    function: &mut MirFunction,
    state: &mut BodyState,
    ctx: &BodyCtx<'_>,
    instr: &MirInstr,
) -> Result<(), &'static str> {
    let Some((dest, address)) = load_parts(instr) else {
        return Err("unsupported_op");
    };
    let Some(meta) = consume_indexed(address, state) else {
        if ctx.addrinfo.slot(address).is_none() || !ctx.effects.slot_writes.is_empty() {
            return Err("unsupported_op");
        }
        return hoist_instr(function, state, ctx, instr);
    };
    let kind = load_kind(instr)?;
    check_scale(meta.scale, kind)?;
    record_kind(state, kind)?;
    let slot = fresh_vec_slot(function);
    let index_addr = fresh_addr(function);
    state.vector_body.push(MirInstr::Index {
        dest: index_addr,
        base: meta.base,
        index: ctx.shape.index,
        scale: meta.scale,
    });
    let slot_addr = push_slot_addr(function, &mut state.vector_body, slot);
    state.vector_body.push(MirInstr::MemCopy {
        dest: slot_addr,
        source: index_addr,
        bytes: 32,
    });
    state.vecs.insert(dest, VecVal { slot, kind });
    state.access_count = state.access_count.saturating_add(1);
    Ok(())
}

pub fn handle_store(
    function: &mut MirFunction,
    state: &mut BodyState,
    ctx: &BodyCtx<'_>,
    instr: &MirInstr,
) -> Result<(), &'static str> {
    let Some((address, value)) = store_parts(instr) else {
        return Err("unsupported_op");
    };
    let Some(meta) = consume_indexed(address, state) else {
        return Err("unsupported_op");
    };
    let kind = store_kind(instr)?;
    check_scale(meta.scale, kind)?;
    record_kind(state, kind)?;
    let source_slot = if let Some(existing) = state.vecs.get(&value).copied() {
        if existing.kind != kind {
            return Err("mixed_types");
        }
        existing.slot
    } else {
        materialize_splat(function, state, ctx, kind, value)?
    };
    let index_addr = fresh_addr(function);
    state.vector_body.push(MirInstr::Index {
        dest: index_addr,
        base: meta.base,
        index: ctx.shape.index,
        scale: meta.scale,
    });
    let slot_addr = push_slot_addr(function, &mut state.vector_body, source_slot);
    state.vector_body.push(MirInstr::MemCopy {
        dest: index_addr,
        source: slot_addr,
        bytes: 32,
    });
    state.access_count = state.access_count.saturating_add(1);
    Ok(())
}
