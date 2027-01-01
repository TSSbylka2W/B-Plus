use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator};
use crate::smt_bv::{Arena, Bv, Lit};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;
use std::collections::VecDeque;

const MAX_PATHS: usize = 64;
const MAX_STEPS: usize = 4096;

struct PathState {
    pc: Lit,
    env: Vec<Option<Bv>>,
    block: usize,
    steps: usize,
}

pub fn execute(
    function: &MirFunction,
    arena: &mut Arena,
    params: &[Bv],
    guards: &mut Vec<Lit>,
) -> Option<Bv> {
    if function.entry.index() >= function.blocks.len() || params.len() != function.params.len() {
        return None;
    }
    let mut initial = vec![Some(arena.bv_const_width(0)); function.vregs.len()];
    for (param, value) in function.params.iter().zip(params) {
        *initial.get_mut(param.index())? = Some(value.clone());
    }
    let mut work = VecDeque::new();
    work.push_back(PathState {
        pc: Lit::TRUE,
        env: initial,
        block: function.entry.index(),
        steps: 0,
    });
    let mut results = Vec::new();
    while let Some(mut state) = work.pop_front() {
        if state.steps > MAX_STEPS || work.len().saturating_add(results.len()) > MAX_PATHS {
            return None;
        }
        let block = function.blocks.get(state.block)?;
        for instr in &block.instrs {
            state.steps = state.steps.checked_add(1)?;
            if state.steps > MAX_STEPS {
                return None;
            }
            execute_instr(function, instr, state.pc, arena, &mut state.env, guards)?;
        }
        match block.terminator.as_ref()? {
            MirTerminator::Goto(target) => {
                state.block = target.index();
                state.steps = state.steps.checked_add(1)?;
                work.push_back(state);
            }
            MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                let flag = state.env.get(condition.index())?.as_ref()?.clone();
                if let Some(value) = Arena::is_const(&flag) {
                    state.block = if value == 0 {
                        else_block.index()
                    } else {
                        then_block.index()
                    };
                    work.push_back(state);
                    continue;
                }
                let nonzero = arena.bv_nonzero(&flag);
                let then_pc = arena.and(state.pc, nonzero);
                let else_pc = arena.and(state.pc, nonzero.not());
                if then_pc != Lit::FALSE {
                    let mut then_state = clone_state(&state);
                    then_state.pc = then_pc;
                    then_state.block = then_block.index();
                    work.push_back(then_state);
                }
                if else_pc != Lit::FALSE {
                    state.pc = else_pc;
                    state.block = else_block.index();
                    work.push_back(state);
                }
            }
            MirTerminator::Return(Some(reg)) => {
                let value = state.env.get(reg.index())?.as_ref()?.clone();
                results.push((state.pc, value));
                if results.len() > MAX_PATHS {
                    return None;
                }
            }
            MirTerminator::Return(None) => return None,
            MirTerminator::Unreachable => {}
        }
    }
    if results.is_empty() {
        return None;
    }
    let mut combined = Arena::bv_const(0);
    for (pc, value) in results.into_iter().rev() {
        if pc == Lit::TRUE {
            combined = value;
        } else if pc != Lit::FALSE {
            combined = arena.bv_ite(pc, &value, &combined);
        }
    }
    Some(combined)
}

fn clone_state(state: &PathState) -> PathState {
    PathState {
        pc: state.pc,
        env: state.env.clone(),
        block: state.block,
        steps: state.steps,
    }
}

fn vreg_ty(function: &MirFunction, reg: MirVReg) -> Ty {
    function
        .vregs
        .get(reg.index())
        .map_or(Ty::Any, |info| info.ty.clone())
}

fn execute_instr(
    function: &MirFunction,
    instr: &MirInstr,
    pc: Lit,
    arena: &mut Arena,
    env: &mut [Option<Bv>],
    guards: &mut Vec<Lit>,
) -> Option<()> {
    match instr {
        MirInstr::Const {
            dest,
            value: MirConst::Int(bits),
        } => set(env, *dest, arena.bv_const_width(*bits)),
        MirInstr::Copy { dest, source } => {
            let value = get(env, *source)?;
            set(env, *dest, value)
        }
        MirInstr::Binary { .. } => execute_binary(function, instr, pc, arena, env, guards),
        MirInstr::Unary { dest, op, operand } => {
            let value = get(env, *operand)?;
            let result = match op {
                UnaryOp::Negate => arena.bv_neg(&value),
                UnaryOp::Not => {
                    let cond = arena.bv_nonzero(&value).not();
                    arena.bv_bool(cond)
                }
                UnaryOp::BitNot => arena.bv_not(&value),
                UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference => value,
            };
            set(env, *dest, result)
        }
        MirInstr::Cast {
            dest,
            operand,
            target,
        } => {
            let value = get(env, *operand)?;
            let source = vreg_ty(function, *operand);
            if source.is_float() || target.is_float() {
                return None;
            }
            let result = arena.bv_cast(&value, target)?;
            set(env, *dest, result)
        }
        MirInstr::Select {
            dest,
            condition,
            then_value,
            else_value,
        } => {
            let flag = get(env, *condition)?;
            let cond = arena.bv_nonzero(&flag);
            let then_bv = get(env, *then_value)?;
            let else_bv = get(env, *else_value)?;
            let result = arena.bv_ite(cond, &then_bv, &else_bv);
            set(env, *dest, result)
        }
        MirInstr::BoundsCheck { index, length } => {
            let value = get(env, *index)?;
            let bound = get(env, *length)?;
            let in_bounds = arena.bv_ult(&value, &bound);
            let required = arena.or(pc.not(), in_bounds);
            guards.push(required);
            Some(())
        }
        MirInstr::Prefetch { .. } => Some(()),
        _ => None,
    }
}

fn execute_binary(
    function: &MirFunction,
    instr: &MirInstr,
    pc: Lit,
    arena: &mut Arena,
    env: &mut [Option<Bv>],
    guards: &mut Vec<Lit>,
) -> Option<()> {
    let MirInstr::Binary {
        dest,
        op,
        left,
        right,
    } = instr
    else {
        return None;
    };
    let (dest, op, left, right) = (*dest, *op, *left, *right);
    let left_type = vreg_ty(function, left);
    if left_type.is_float() {
        return None;
    }
    let unsigned = matches!(&left_type, Ty::Int(kind) if !kind.is_signed());
    let left_value = get(env, left)?;
    let right_value = get(env, right)?;
    let result = match op {
        BinaryOp::Add => arena.bv_add(&left_value, &right_value),
        BinaryOp::Subtract => arena.bv_sub(&left_value, &right_value),
        BinaryOp::Multiply => arena.bv_mul(&left_value, &right_value),
        BinaryOp::Divide | BinaryOp::Remainder => {
            let nonzero = arena.bv_nonzero(&right_value);
            let required = arena.or(pc.not(), nonzero);
            guards.push(required);
            let (quotient, remainder) = if unsigned {
                arena.bv_udivrem(&left_value, &right_value)
            } else {
                arena.bv_sdivrem(&left_value, &right_value)
            };
            if op == BinaryOp::Divide {
                quotient
            } else {
                remainder
            }
        }
        BinaryOp::BitAnd => arena.bv_and(&left_value, &right_value),
        BinaryOp::BitOr => arena.bv_or(&left_value, &right_value),
        BinaryOp::BitXor => arena.bv_xor(&left_value, &right_value),
        BinaryOp::ShiftLeft => arena.bv_shl(&left_value, &right_value),
        BinaryOp::ShiftRight if unsigned => arena.bv_lshr(&left_value, &right_value),
        BinaryOp::ShiftRight => arena.bv_ashr(&left_value, &right_value),
        BinaryOp::Equal | BinaryOp::NotEqual => {
            let equal = arena.bv_equal(&left_value, &right_value);
            let cond = if op == BinaryOp::Equal {
                equal
            } else {
                equal.not()
            };
            arena.bv_bool(cond)
        }
        BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual => {
            let cond = compare_binary(arena, op, &left_value, &right_value, unsigned);
            arena.bv_bool(cond)
        }
        BinaryOp::LogicalAnd => {
            let first = arena.bv_nonzero(&left_value);
            let second = arena.bv_nonzero(&right_value);
            let cond = arena.and(first, second);
            arena.bv_bool(cond)
        }
        BinaryOp::LogicalOr => {
            let first = arena.bv_nonzero(&left_value);
            let second = arena.bv_nonzero(&right_value);
            let cond = arena.or(first, second);
            arena.bv_bool(cond)
        }
    };
    set(env, dest, result)
}

fn compare_binary(arena: &mut Arena, op: BinaryOp, left: &Bv, right: &Bv, unsigned: bool) -> Lit {
    match (op, unsigned) {
        (BinaryOp::Less, true) => arena.bv_ult(left, right),
        (BinaryOp::Less, false) => arena.bv_slt(left, right),
        (BinaryOp::LessEqual, true) => arena.bv_ule(left, right),
        (BinaryOp::LessEqual, false) => arena.bv_sle(left, right),
        (BinaryOp::Greater, true) => arena.bv_ugt(left, right),
        (BinaryOp::Greater, false) => arena.bv_sgt(left, right),
        (BinaryOp::GreaterEqual, true) => arena.bv_uge(left, right),
        _ => arena.bv_sge(left, right),
    }
}

fn get(env: &[Option<Bv>], reg: MirVReg) -> Option<Bv> {
    env.get(reg.index())?.clone()
}

fn set(env: &mut [Option<Bv>], reg: MirVReg, value: Bv) -> Option<()> {
    *env.get_mut(reg.index())? = Some(value);
    Some(())
}
