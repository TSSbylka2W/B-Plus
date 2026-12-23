use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_inline_remap::remap_instr;
use crate::opt_polyhedral_emit::{add_block, push_branch, push_goto};
use crate::opt_vectorize_emit::{
    emit_word_stores, fresh_addr, fresh_bool, fresh_vreg, lanes_for, pattern_for, push_binary,
    push_const_i64,
};
use crate::opt_vectorize_state::{BodyState, HeaderPlan, LoopShape, Reduction};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

struct GuardParts {
    instrs: Vec<MirInstr>,
    guard: MirVReg,
    one: Option<MirVReg>,
    lanes_const: MirVReg,
}

fn identity_for(op: BinaryOp) -> u64 {
    match op {
        BinaryOp::BitAnd => u64::MAX,
        _ => 0,
    }
}

fn emit_remaining(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    bound: MirVReg,
    index: MirVReg,
    inclusive: bool,
    one: Option<MirVReg>,
) -> Result<MirVReg, &'static str> {
    let base = if inclusive {
        let one = one.ok_or("internal")?;
        push_binary(function, out, BinaryOp::Add, bound, one)
    } else {
        bound
    };
    Ok(push_binary(function, out, BinaryOp::Subtract, base, index))
}

fn push_compare(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    op: BinaryOp,
    left: MirVReg,
    right: MirVReg,
) -> MirVReg {
    let dest = fresh_bool(function);
    out.push(MirInstr::Binary {
        dest,
        op,
        left,
        right,
    });
    dest
}

fn build_preheader(
    function: &mut MirFunction,
    state: &mut BodyState,
    shape: &LoopShape,
    plan: &HeaderPlan,
    reductions: &[Reduction],
    lanes: u8,
) -> Result<GuardParts, &'static str> {
    let mut instrs = function
        .blocks
        .get(shape.preheader)
        .map(|block| block.instrs.clone())
        .ok_or("shape")?;
    let header_instrs = function
        .blocks
        .get(shape.header)
        .map(|block| block.instrs.clone())
        .ok_or("shape")?;
    for (position, instr) in header_instrs.iter().enumerate() {
        if position == shape.compare_pos {
            continue;
        }
        instrs.push(remap_instr(instr, &plan.map, 0));
    }
    for reduction in reductions {
        let pattern = pattern_for(identity_for(reduction.fold_op), reduction.kind);
        emit_word_stores(function, &mut instrs, reduction.acc_slot, pattern);
    }
    let mut hoisted = std::mem::take(&mut state.preheader);
    instrs.append(&mut hoisted);
    let one = if shape.inclusive {
        Some(push_const_i64(function, &mut instrs, 1))
    } else {
        None
    };
    let lanes_const = push_const_i64(function, &mut instrs, i64::from(lanes));
    let remaining = emit_remaining(
        function,
        &mut instrs,
        plan.mapped_bound,
        shape.index,
        shape.inclusive,
        one,
    )?;
    let guard = push_compare(
        function,
        &mut instrs,
        BinaryOp::GreaterEqual,
        remaining,
        lanes_const,
    );
    Ok(GuardParts {
        instrs,
        guard,
        one,
        lanes_const,
    })
}

fn build_vh(
    function: &mut MirFunction,
    shape: &LoopShape,
    plan: &HeaderPlan,
    parts: &GuardParts,
) -> Result<(Vec<MirInstr>, MirVReg), &'static str> {
    let mut instrs = Vec::new();
    let remaining = emit_remaining(
        function,
        &mut instrs,
        plan.mapped_bound,
        shape.index,
        shape.inclusive,
        parts.one,
    )?;
    let guard = push_compare(
        function,
        &mut instrs,
        BinaryOp::GreaterEqual,
        remaining,
        parts.lanes_const,
    );
    Ok((instrs, guard))
}

fn emit_lane_fold(function: &mut MirFunction, out: &mut Vec<MirInstr>, spec: &Reduction) {
    let size = i64::try_from(spec.kind.size()).unwrap_or(8);
    for lane in 0..lanes_for(spec.kind) {
        let offset = i64::from(lane).checked_mul(size).unwrap_or(0);
        let base = fresh_addr(function);
        out.push(MirInstr::SlotAddr {
            dest: base,
            slot: spec.acc_slot,
        });
        let address = if offset == 0 {
            base
        } else {
            let dest = fresh_addr(function);
            out.push(MirInstr::Offset {
                dest,
                base,
                bytes: offset,
            });
            dest
        };
        let value = fresh_vreg(function, Ty::Int(spec.kind));
        out.push(MirInstr::Load {
            dest: value,
            address,
            ty: Ty::Int(spec.kind),
        });
        out.push(MirInstr::Binary {
            dest: spec.acc,
            op: spec.op,
            left: spec.acc,
            right: value,
        });
    }
}

fn build_ep(function: &mut MirFunction, reductions: &[Reduction]) -> Vec<MirInstr> {
    let mut instrs = Vec::new();
    for reduction in reductions {
        emit_lane_fold(function, &mut instrs, reduction);
    }
    instrs
}

pub fn finish_vector_loop(
    function: &mut MirFunction,
    state: &mut BodyState,
    shape: &LoopShape,
    plan: &HeaderPlan,
) -> Result<(), &'static str> {
    let kind = state.kind.ok_or("internal")?;
    let lanes = lanes_for(kind);
    let reductions = state.reductions.clone();
    let mut parts = build_preheader(function, state, shape, plan, &reductions, lanes)?;
    let (guard_instrs, guard_cond) = build_vh(function, shape, plan, &parts)?;
    let mut vector_instrs = std::mem::take(&mut state.vector_body);
    vector_instrs.push(MirInstr::Binary {
        dest: shape.index,
        op: BinaryOp::Add,
        left: shape.index,
        right: parts.lanes_const,
    });
    let ep_instrs = build_ep(function, &reductions);
    let vh = function.blocks.len();
    let vb = vh.saturating_add(1);
    let ep = if reductions.is_empty() {
        None
    } else {
        Some(vh.saturating_add(2))
    };
    let Some(preheader) = function.blocks.get_mut(shape.preheader) else {
        return Err("internal");
    };
    preheader.instrs = std::mem::take(&mut parts.instrs);
    preheader.terminator = Some(MirTerminator::Branch {
        condition: parts.guard,
        then_block: MirBlockId::new(vh),
        else_block: MirBlockId::new(shape.header),
    });
    let guard_block = add_block(function, guard_instrs);
    let vector_block = add_block(function, vector_instrs);
    let added_ep = if ep.is_some() {
        Some(add_block(function, ep_instrs))
    } else {
        None
    };
    if guard_block != vh || vector_block != vb || added_ep != ep {
        return Err("internal");
    }
    push_branch(
        function,
        guard_block,
        guard_cond,
        vector_block,
        ep.unwrap_or(shape.header),
    );
    push_goto(function, vector_block, guard_block);
    if let Some(ep_index) = added_ep {
        push_goto(function, ep_index, shape.header);
    }
    Ok(())
}
