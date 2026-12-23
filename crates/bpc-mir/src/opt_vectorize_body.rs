use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_inline_remap::remap_instr;
use crate::opt_stream_fusion_ops::{instr_dest, movable_setup};
use crate::opt_vectorize_body_mem::{handle_load, handle_store};
use crate::opt_vectorize_body_vec::{copy_vector, handle_binary, vector_operand};
use crate::opt_vectorize_emit::{fresh_vreg, read_operands, terminator_operands};
use crate::opt_vectorize_state::{BodyCtx, BodyState, IndexedAddr, LoopShape};
use std::collections::{HashMap, HashSet};

pub fn collect_body_defs(function: &MirFunction, shape: &LoopShape) -> HashSet<MirVReg> {
    function
        .blocks
        .get(shape.body)
        .map_or_else(HashSet::new, |block| {
            block.instrs.iter().filter_map(instr_dest).collect()
        })
}

pub fn resolve_invariant(
    state: &BodyState,
    ctx: &BodyCtx<'_>,
    operand: MirVReg,
) -> Result<MirVReg, &'static str> {
    if let Some(mapped) = state.mapped.get(&operand).copied() {
        return Ok(mapped);
    }
    if operand == ctx.shape.index || state.body_defs.contains(&operand) {
        return Err("scalar_varying");
    }
    if ctx.header_defined.contains(&operand) {
        return ctx
            .header_map
            .get(&operand)
            .copied()
            .ok_or("header_unsupported");
    }
    Ok(operand)
}

fn check_invariant_operands(
    state: &BodyState,
    ctx: &BodyCtx<'_>,
    instr: &MirInstr,
) -> Result<(), &'static str> {
    for operand in read_operands(instr) {
        if operand == ctx.shape.index {
            return Err("scalar_varying");
        }
        if state.body_defs.contains(&operand) && !state.mapped.contains_key(&operand) {
            return Err("scalar_varying");
        }
        if ctx.header_defined.contains(&operand) && !ctx.header_map.contains_key(&operand) {
            return Err("header_unsupported");
        }
    }
    Ok(())
}

pub fn hoist_instr(
    function: &mut MirFunction,
    state: &mut BodyState,
    ctx: &BodyCtx<'_>,
    instr: &MirInstr,
) -> Result<(), &'static str> {
    check_invariant_operands(state, ctx, instr)?;
    let dest = instr_dest(instr).ok_or("unsupported_op")?;
    let ty = function
        .vregs
        .get(dest.index())
        .map(|info| info.ty.clone())
        .ok_or("internal")?;
    let fresh = fresh_vreg(function, ty);
    let mut map = HashMap::new();
    map.extend(ctx.header_map.iter().map(|(key, value)| (*key, *value)));
    map.extend(state.mapped.iter().map(|(key, value)| (*key, *value)));
    map.insert(dest, fresh);
    let remapped = remap_instr(instr, &map, 0);
    state.preheader.push(remapped);
    state.mapped.insert(dest, fresh);
    Ok(())
}

fn hoist_or_error(
    function: &mut MirFunction,
    state: &mut BodyState,
    ctx: &BodyCtx<'_>,
    instr: &MirInstr,
) -> Result<(), &'static str> {
    if !movable_setup(instr, ctx.facts) {
        return Err("unsupported_op");
    }
    hoist_instr(function, state, ctx, instr)
}

fn handle_index(
    function: &mut MirFunction,
    state: &mut BodyState,
    ctx: &BodyCtx<'_>,
    instr: &MirInstr,
) -> Result<(), &'static str> {
    let MirInstr::Index {
        dest,
        base,
        index,
        scale,
    } = instr
    else {
        return Err("unsupported_op");
    };
    if *index == ctx.shape.index {
        let mapped_base = resolve_invariant(state, ctx, *base)?;
        state.indexed.insert(
            *dest,
            IndexedAddr {
                base: mapped_base,
                scale: *scale,
                used: false,
            },
        );
        return Ok(());
    }
    hoist_or_error(function, state, ctx, instr)
}

fn body_used_outside(
    function: &MirFunction,
    shape: &LoopShape,
    forbidden: &HashSet<MirVReg>,
) -> bool {
    for (index, block) in function.blocks.iter().enumerate() {
        if index == shape.body {
            continue;
        }
        for instr in &block.instrs {
            if read_operands(instr)
                .into_iter()
                .any(|operand| forbidden.contains(&operand))
            {
                return true;
            }
        }
    }
    function.blocks.iter().any(|block| {
        terminator_operands(block.terminator.as_ref())
            .into_iter()
            .any(|operand| forbidden.contains(&operand))
    })
}

fn index_used_outside_loop(function: &MirFunction, shape: &LoopShape) -> bool {
    for (index, block) in function.blocks.iter().enumerate() {
        if index == shape.header || index == shape.body || index == shape.preheader {
            continue;
        }
        if block
            .instrs
            .iter()
            .any(|instr| read_operands(instr).contains(&shape.index))
            || terminator_operands(block.terminator.as_ref()).contains(&shape.index)
        {
            return true;
        }
    }
    false
}

fn check_live_out(
    function: &MirFunction,
    shape: &LoopShape,
    state: &BodyState,
) -> Result<(), &'static str> {
    if index_used_outside_loop(function, shape) {
        return Err("index_live_out");
    }
    let forbidden: HashSet<MirVReg> = state
        .body_defs
        .iter()
        .copied()
        .filter(|reg| *reg != shape.index)
        .filter(|reg| {
            !state
                .reductions
                .iter()
                .any(|reduction| reduction.acc == *reg)
        })
        .collect();
    if body_used_outside(function, shape, &forbidden) {
        return Err("scalar_varying");
    }
    Ok(())
}

fn translate_instr(
    function: &mut MirFunction,
    state: &mut BodyState,
    ctx: &BodyCtx<'_>,
    pos: usize,
    instr: &MirInstr,
) -> Result<(), &'static str> {
    match instr {
        MirInstr::Load { .. } | MirInstr::LoadBe { .. } => handle_load(function, state, ctx, instr),
        MirInstr::Store { .. } | MirInstr::StoreBe { .. } => {
            handle_store(function, state, ctx, instr)
        }
        MirInstr::Index { .. } => handle_index(function, state, ctx, instr),
        MirInstr::Binary { .. } => {
            if handle_binary(function, state, ctx, pos, instr)? {
                Ok(())
            } else {
                hoist_or_error(function, state, ctx, instr)
            }
        }
        MirInstr::Copy { .. } => {
            if copy_vector(state, instr) {
                return Ok(());
            }
            if vector_operand(state, instr) {
                return Err("unsupported_op");
            }
            hoist_or_error(function, state, ctx, instr)
        }
        MirInstr::Const { .. }
        | MirInstr::Unary { .. }
        | MirInstr::Cast { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Offset { .. }
        | MirInstr::Select { .. } => {
            if vector_operand(state, instr) {
                return Err("unsupported_op");
            }
            hoist_or_error(function, state, ctx, instr)
        }
        MirInstr::Call { .. } => Err("Call"),
        _ => Err("unsupported_op"),
    }
}

pub fn translate_body(
    function: &mut MirFunction,
    state: &mut BodyState,
    ctx: &BodyCtx<'_>,
) -> Result<(), &'static str> {
    let instrs = function
        .blocks
        .get(ctx.shape.body)
        .map(|block| block.instrs.clone())
        .ok_or("shape")?;
    for (pos, instr) in instrs.iter().enumerate() {
        if pos == ctx.shape.stride_pos {
            continue;
        }
        translate_instr(function, state, ctx, pos, instr)?;
    }
    if state.indexed.values().any(|meta| !meta.used) {
        return Err("unsupported_op");
    }
    if state.reductions.is_empty() && state.access_count == 0 {
        return Err("no_vector_access");
    }
    check_live_out(function, ctx.shape, state)?;
    Ok(())
}
