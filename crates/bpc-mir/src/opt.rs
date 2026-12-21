use crate::ids::MirVReg;
use crate::ir::{MirBlock, MirConst, MirFunction, MirInstr, MirProgram, MirTerminator};
use crate::opt_assign::coalesce_into_def;
use crate::opt_cfg::{eliminate_dead_code, remove_unreachable};
use crate::opt_const::{const_u64, fold_binary, fold_cast, fold_unary};
use crate::opt_copy::{coalesce_single_def_copies, propagate_copies};
use crate::opt_simplify::simplify_binary;
use crate::opt_slot_copy::forward_slot_copies;

use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;
use std::collections::HashMap;

pub fn optimize_program(program: &mut MirProgram) {
    for function in &mut program.functions {
        if function.secret {
            continue;
        }
        optimize_function(function);
    }
    crate::opt_inline::inline_program(program);
    for function in &mut program.functions {
        if function.secret {
            continue;
        }
        optimize_function(function);
    }
    crate::opt_string_free::free_strings(program);
    for function in &program.functions {
        if function.secret {
            continue;
        }
        verify_after_pass(function, "free_strings");
    }
}

fn verify_after_pass(function: &MirFunction, stage: &str) {
    if !cfg!(debug_assertions) {
        return;
    }
    #[cfg(debug_assertions)]
    debug_assert!(
        crate::verify::verify_one(function),
        "MIR verifier rejected `{}` after {stage}",
        function.name
    );
    #[cfg(not(debug_assertions))]
    let _ = (function, stage);
}

fn optimize_function(function: &mut MirFunction) {
    fold_constants(function);
    verify_after_pass(function, "fold_constants");
    remove_unreachable(function);
    crate::opt_cast::lower_noop_casts(function);
    verify_after_pass(function, "lower_noop_casts");
    propagate_copies(function);
    coalesce_into_def(function);
    coalesce_single_def_copies(function);
    forward_slot_copies(function);
    crate::opt_bce::eliminate_bounds_checks(function);
    verify_after_pass(function, "eliminate_bounds_checks");
    crate::opt_strength::reduce_strength(function);
    crate::opt_algebra::simplify_algebra(function);
    crate::opt_closed_form::reduce_closed_form(function);
    verify_after_pass(function, "reduce_closed_form");
    crate::opt_branch::fold_proven_branches(function);
    remove_unreachable(function);
    crate::opt_select::select_diamonds(function);
    verify_after_pass(function, "select_diamonds");
    crate::opt_select_div::specialize_select_divisions(function);
    crate::opt_chain::simplify_address_chains(function);
    crate::opt_mem::forward_memory(function);
    propagate_copies(function);
    coalesce_single_def_copies(function);
    verify_after_pass(function, "forward_memory");
    crate::opt_licm::hoist_invariants(function);
    verify_after_pass(function, "hoist_invariants");
    crate::opt_stream_fusion::fuse_streams(function);
    verify_after_pass(function, "fuse_streams");
    crate::opt_ctfe::fold_constant_loops(function);
    verify_after_pass(function, "fold_constant_loops");
    crate::opt_dse::eliminate_dead_stores(function);
    eliminate_dead_code(function);
    verify_after_pass(function, "eliminate_dead_stores");
}

fn vreg_ty(function: &MirFunction, reg: MirVReg) -> &Ty {
    function
        .vregs
        .get(reg.index())
        .map_or(&Ty::Any, |info| &info.ty)
}

pub fn const_instr(dest: MirVReg, value: u64) -> MirInstr {
    MirInstr::Const {
        dest,
        value: MirConst::Int(value),
    }
}

fn fold_constants(function: &mut MirFunction) {
    let count = function.blocks.len();
    for index in 0..count {
        let mut block = std::mem::replace(
            &mut function.blocks[index],
            MirBlock {
                instrs: Vec::new(),
                terminator: None,
            },
        );
        let consts = fold_block(&mut block, function);
        function.blocks[index] = block;
        fold_branch(function, index, &consts);
    }
}

fn fold_branch(function: &mut MirFunction, index: usize, consts: &HashMap<MirVReg, u64>) {
    let Some(MirTerminator::Branch {
        condition,
        then_block,
        else_block,
    }) = function
        .blocks
        .get(index)
        .and_then(|block| block.terminator.clone())
    else {
        return;
    };
    let Some(value) = consts.get(&condition).copied() else {
        return;
    };
    let target = if value == 0 { else_block } else { then_block };
    if let Some(block) = function.blocks.get_mut(index) {
        block.terminator = Some(MirTerminator::Goto(target));
    }
}

fn fold_block(block: &mut MirBlock, function: &MirFunction) -> HashMap<MirVReg, u64> {
    let mut consts = HashMap::new();
    let mut instrs = Vec::with_capacity(block.instrs.len());
    for instr in block.instrs.drain(..) {
        instrs.push(fold_instr(instr, &mut consts, function));
    }
    block.instrs = instrs;
    consts
}

fn fold_instr(
    instr: MirInstr,
    consts: &mut HashMap<MirVReg, u64>,
    function: &MirFunction,
) -> MirInstr {
    match instr {
        MirInstr::Const { dest, value } => {
            set_const(consts, dest, const_u64(&value));
            MirInstr::Const { dest, value }
        }
        MirInstr::Copy { dest, source } => {
            let value = consts.get(&source).copied();
            set_const(consts, dest, value);
            value.map_or(MirInstr::Copy { dest, source }, |bits| {
                const_instr(dest, bits)
            })
        }
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => fold_binary_instr(dest, op, left, right, consts, function),
        MirInstr::Unary { dest, op, operand } => {
            let value = consts.get(&operand).copied();
            let ty = vreg_ty(function, operand);
            let no_op = matches!(
                op,
                UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference
            );
            let folded = if no_op {
                value
            } else {
                value.and_then(|bits| fold_unary(op, bits, ty))
            };
            set_const(consts, dest, folded);
            let fallback = if no_op {
                MirInstr::Copy {
                    dest,
                    source: operand,
                }
            } else {
                MirInstr::Unary { dest, op, operand }
            };
            folded.map_or(fallback, |bits| const_instr(dest, bits))
        }
        MirInstr::Select {
            dest,
            condition,
            then_value,
            else_value,
        } => crate::opt_select::fold_select(dest, condition, then_value, else_value, consts),
        MirInstr::Cast {
            dest,
            operand,
            target,
        } => {
            let value = consts.get(&operand).copied();
            let source = vreg_ty(function, operand);
            let folded = value.and_then(|bits| fold_cast(bits, source, &target));
            if let Some(bits) = folded {
                set_const(consts, dest, Some(bits));
                const_instr(dest, bits)
            } else {
                set_const(consts, dest, None);
                MirInstr::Cast {
                    dest,
                    operand,
                    target,
                }
            }
        }
        other => {
            forget_dest(consts, &other);
            other
        }
    }
}

fn fold_binary_instr(
    dest: MirVReg,
    op: BinaryOp,
    left: MirVReg,
    right: MirVReg,
    consts: &mut HashMap<MirVReg, u64>,
    function: &MirFunction,
) -> MirInstr {
    let left_value = consts.get(&left).copied();
    let right_value = consts.get(&right).copied();
    let ty = vreg_ty(function, left);
    let folded = match (left_value, right_value) {
        (Some(a), Some(b)) => fold_binary(op, a, b, ty),
        _ => None,
    };
    if let Some(bits) = folded {
        set_const(consts, dest, Some(bits));
        return const_instr(dest, bits);
    }
    let simplified = simplify_binary(op, dest, left, right, left_value, right_value, ty);
    forget_dest(consts, &simplified);
    if let MirInstr::Const {
        dest: target,
        value: MirConst::Int(bits),
    } = &simplified
    {
        consts.insert(*target, *bits);
    }
    simplified
}

pub fn set_const(consts: &mut HashMap<MirVReg, u64>, dest: MirVReg, value: Option<u64>) {
    if let Some(bits) = value {
        consts.insert(dest, bits);
    } else {
        consts.remove(&dest);
    }
}

fn forget_dest(consts: &mut HashMap<MirVReg, u64>, instr: &MirInstr) {
    if let Some(dest) = defined_vreg(instr) {
        consts.remove(&dest);
    }
}

pub fn defined_vreg(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Load { dest, .. }
        | MirInstr::LoadBe { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::Select { dest, .. }
        | MirInstr::VectorCompare { dest, .. }
        | MirInstr::ScanEq { dest, .. } => Some(*dest),
        MirInstr::Call { dest, .. } => *dest,
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::VectorBinary { .. }
        | MirInstr::VectorUnary { .. }
        | MirInstr::ShuffleLut { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. } => None,
    }
}
