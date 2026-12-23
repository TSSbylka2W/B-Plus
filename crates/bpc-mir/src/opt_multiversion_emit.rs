use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_multiversion_remap::{fresh, remap};
use crate::opt_multiversion_shape::LoopPlan;
use crate::opt_polyhedral_emit::{
    add_block, emit_binary, emit_const, push_branch, push_goto, push_instr,
};
use crate::opt_stream_fusion_ops::instr_dest;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

fn clone_setup(
    function: &mut MirFunction,
    plan: &LoopPlan,
    map: &mut Vec<(MirVReg, MirVReg)>,
) -> Result<Vec<MirInstr>, &'static str> {
    for instr in &plan.header_setup {
        let Some(dest) = instr_dest(instr) else {
            continue;
        };
        if map.iter().any(|(from, _)| *from == dest) {
            continue;
        }
        let ty = function
            .vregs
            .get(dest.index())
            .map_or(Ty::Any, |info| info.ty.clone());
        let fresh = fresh(function, ty);
        map.push((dest, fresh));
    }
    let mut cloned = Vec::with_capacity(plan.header_setup.len());
    for instr in &plan.header_setup {
        let remapped = remap(instr, map, plan.index, plan.index).ok_or("remap")?;
        cloned.push(remapped);
    }
    Ok(cloned)
}

fn init_remaining(
    function: &mut MirFunction,
    preheader: usize,
    plan: &LoopPlan,
    bound: MirVReg,
    remaining: MirVReg,
) {
    let diff = emit_binary(function, preheader, BinaryOp::Subtract, bound, plan.index);
    let count = if plan.inclusive {
        let one = emit_const(function, preheader, 1);
        emit_binary(function, preheader, BinaryOp::Add, diff, one)
    } else {
        diff
    };
    push_instr(
        function,
        preheader,
        MirInstr::Copy {
            dest: remaining,
            source: count,
        },
    );
}

fn fill_body(
    function: &mut MirFunction,
    plan: &LoopPlan,
    block: usize,
    next: usize,
    step: usize,
    header_map: &[(MirVReg, MirVReg)],
) -> Result<(), &'static str> {
    let step_index = if step == 0 {
        plan.index
    } else {
        let offset = emit_const(function, block, i64::try_from(step).unwrap_or(0));
        emit_binary(function, block, BinaryOp::Add, plan.index, offset)
    };
    for (pos, instr) in plan.body_instrs.iter().enumerate() {
        if plan.skip_body.contains(&pos) {
            continue;
        }
        let remapped = remap(instr, header_map, plan.index, step_index).ok_or("remap")?;
        push_instr(function, block, remapped);
    }
    push_goto(function, block, next);
    Ok(())
}

fn fill_latch(
    function: &mut MirFunction,
    plan: &LoopPlan,
    latch: usize,
    header_main: usize,
    remaining: MirVReg,
    width: MirVReg,
) {
    let advanced = emit_binary(function, latch, BinaryOp::Add, plan.index, width);
    push_instr(
        function,
        latch,
        MirInstr::Copy {
            dest: plan.index,
            source: advanced,
        },
    );
    let reduced = emit_binary(function, latch, BinaryOp::Subtract, remaining, width);
    push_instr(
        function,
        latch,
        MirInstr::Copy {
            dest: remaining,
            source: reduced,
        },
    );
    push_goto(function, latch, header_main);
}

pub fn apply_split(
    function: &mut MirFunction,
    plan: &LoopPlan,
    width: i64,
) -> Result<(), &'static str> {
    let mut header_map = Vec::new();
    let setup = clone_setup(function, plan, &mut header_map)?;
    let preheader = plan.preheader;
    for instr in setup {
        push_instr(function, preheader, instr);
    }
    let bound = header_map
        .iter()
        .find(|(from, _)| *from == plan.bound)
        .map_or(plan.bound, |(_, to)| *to);
    let width_reg = emit_const(function, preheader, width);
    let remaining = fresh(function, Ty::Int(IntKind::I64));
    init_remaining(function, preheader, plan, bound, remaining);
    let main_header = add_block(function, Vec::new());
    push_goto(function, preheader, main_header);
    let guard = emit_binary(
        function,
        main_header,
        BinaryOp::GreaterEqual,
        remaining,
        width_reg,
    );
    let count = usize::try_from(width).map_err(|_| "internal")?;
    let mut bodies = Vec::with_capacity(count);
    for _ in 0..count {
        bodies.push(add_block(function, Vec::new()));
    }
    let main_latch = add_block(function, Vec::new());
    let first = *bodies.first().ok_or("internal")?;
    push_branch(function, main_header, guard, first, plan.header);
    for (step, block) in bodies.iter().copied().enumerate() {
        let next = bodies.get(step + 1).copied().unwrap_or(main_latch);
        fill_body(function, plan, block, next, step, &header_map)?;
    }
    fill_latch(
        function,
        plan,
        main_latch,
        main_header,
        remaining,
        width_reg,
    );
    Ok(())
}
