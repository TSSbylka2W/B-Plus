use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;
use std::collections::HashMap;

#[path = "verify_tv_mem.rs"]
mod mem_impl;

const MAX_STEPS: usize = 8192;
const MAX_BLOCK_VISITS: usize = 64;
const MAX_MEM_OP: u64 = 4096;

#[derive(Clone, Copy)]
struct Addr {
    root: u64,
    offset: i64,
}

struct State {
    regs: Vec<u64>,
    addresses: Vec<Option<Addr>>,
    memory: HashMap<(u64, i64), u8>,
}

pub(super) fn instruction_supported(function: &MirFunction, instr: &MirInstr) -> bool {
    match instr {
        MirInstr::Const {
            value: MirConst::Int(_),
            ..
        }
        | MirInstr::Copy { .. }
        | MirInstr::Select { .. }
        | MirInstr::MulHigh { .. }
        | MirInstr::Offset { .. }
        | MirInstr::Index { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => true,
        MirInstr::Binary { left, .. } => !vreg_ty(function, *left).is_float(),
        MirInstr::Unary { operand, .. } => !vreg_ty(function, *operand).is_float(),
        MirInstr::Cast {
            operand, target, ..
        } => !vreg_ty(function, *operand).is_float() && !target.is_float(),
        MirInstr::SlotAddr { slot, .. } => slot.index() < function.slots.len(),
        MirInstr::Zero { bytes, .. } | MirInstr::MemCopy { bytes, .. } => *bytes <= MAX_MEM_OP,
        MirInstr::Load { ty, .. } | MirInstr::Store { ty, .. } => {
            ty.is_scalar() && !ty.is_float()
        }
        _ => false,
    }
}

pub(super) fn evaluate(function: &MirFunction, inputs: &[u64]) -> Option<u64> {
    let mut state = State {
        regs: vec![0_u64; function.vregs.len()],
        addresses: vec![None; function.vregs.len()],
        memory: HashMap::new(),
    };
    for (index, param) in function.params.iter().enumerate() {
        let value = *inputs.get(index)?;
        *state.regs.get_mut(param.index())? = value;
    }
    let mut visits = vec![0_usize; function.blocks.len()];
    let mut steps = 0_usize;
    let mut block = function.entry.index();
    loop {
        let visit = visits.get_mut(block)?;
        *visit = visit.checked_add(1)?;
        if *visit > MAX_BLOCK_VISITS {
            return None;
        }
        let current = function.blocks.get(block)?;
        for instr in &current.instrs {
            steps = steps.checked_add(1)?;
            if steps > MAX_STEPS {
                return None;
            }
            execute_instr(function, instr, &mut state)?;
        }
        steps = steps.checked_add(1)?;
        if steps > MAX_STEPS {
            return None;
        }
        match current.terminator.as_ref()? {
            MirTerminator::Goto(target) => block = target.index(),
            MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                let flag = *state.regs.get(condition.index())?;
                block = if flag == 0 {
                    else_block.index()
                } else {
                    then_block.index()
                };
            }
            MirTerminator::Return(Some(reg)) => {
                return state.regs.get(reg.index()).copied();
            }
            MirTerminator::Return(None) | MirTerminator::Unreachable => return None,
        }
    }
}

pub(super) fn vreg_ty(function: &MirFunction, reg: MirVReg) -> Ty {
    function
        .vregs
        .get(reg.index())
        .map_or(Ty::Any, |info| info.ty.clone())
}

fn set_value(state: &mut State, dest: MirVReg, value: u64) -> Option<()> {
    *state.regs.get_mut(dest.index())? = value;
    *state.addresses.get_mut(dest.index())? = None;
    Some(())
}

fn set_address(state: &mut State, dest: MirVReg, address: Addr) -> Option<()> {
    *state.addresses.get_mut(dest.index())? = Some(address);
    Some(())
}

fn execute_instr(
    function: &MirFunction,
    instr: &MirInstr,
    state: &mut State,
) -> Option<()> {
    match instr {
        MirInstr::Const {
            dest,
            value: MirConst::Int(bits),
        } => set_value(state, *dest, *bits)?,
        MirInstr::Copy { dest, source } => {
            if let Some(address) = state
                .addresses
                .get(source.index())
                .copied()
                .flatten()
            {
                set_address(state, *dest, address)?;
            } else {
                let value = *state.regs.get(source.index())?;
                set_value(state, *dest, value)?;
            }
        }
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => {
            let left_ty = vreg_ty(function, *left);
            if left_ty.is_float() {
                return None;
            }
            let unsigned = matches!(&left_ty, Ty::Int(kind) if !kind.is_signed());
            let first = *state.regs.get(left.index())?;
            let second = *state.regs.get(right.index())?;
            let value = evaluate_binary(*op, first, second, unsigned)?;
            set_value(state, *dest, value)?;
        }
        MirInstr::MulHigh { dest, left, right } => {
            let first = u128::from(*state.regs.get(left.index())?);
            let second = u128::from(*state.regs.get(right.index())?);
            let high = u64::try_from((first * second) >> 64).ok()?;
            set_value(state, *dest, high)?;
        }
        MirInstr::Unary { dest, op, operand } => {
            let value = *state.regs.get(operand.index())?;
            set_value(state, *dest, evaluate_unary(*op, value))?;
        }
        MirInstr::Cast {
            dest,
            operand,
            target,
        } => {
            let source = vreg_ty(function, *operand);
            let value = *state.regs.get(operand.index())?;
            set_value(state, *dest, evaluate_cast(value, &source, target)?)?;
        }
        MirInstr::Select {
            dest,
            condition,
            then_value,
            else_value,
        } => {
            let flag = *state.regs.get(condition.index())?;
            let chosen = if flag == 0 { *else_value } else { *then_value };
            if let Some(address) = state
                .addresses
                .get(chosen.index())
                .copied()
                .flatten()
            {
                set_address(state, *dest, address)?;
            } else {
                let value = *state.regs.get(chosen.index())?;
                set_value(state, *dest, value)?;
            }
        }
        _ => mem_impl::execute_memory(instr, state)?,
    }
    Some(())
}

pub(super) fn evaluate_unary(op: UnaryOp, value: u64) -> u64 {
    match op {
        UnaryOp::Negate => value.cast_signed().wrapping_neg().cast_unsigned(),
        UnaryOp::Not => u64::from(value == 0),
        UnaryOp::BitNot => !value,
        UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference => value,
    }
}

pub(super) fn evaluate_cast(value: u64, source: &Ty, target: &Ty) -> Option<u64> {
    if source.is_float() || target.is_float() {
        return None;
    }
    match target {
        Ty::Bool => Some(u64::from(value != 0)),
        Ty::Int(kind) => Some(crate::opt_const::truncate(value, *kind)),
        Ty::Any => Some(value),
        _ => None,
    }
}

pub(super) fn evaluate_binary(op: BinaryOp, left: u64, right: u64, unsigned: bool) -> Option<u64> {
    let signed_left = left.cast_signed();
    let signed_right = right.cast_signed();
    let result = match op {
        BinaryOp::Add => left.wrapping_add(right),
        BinaryOp::Subtract => left.wrapping_sub(right),
        BinaryOp::Multiply => left.wrapping_mul(right),
        BinaryOp::Divide => {
            if right == 0 {
                return None;
            }
            if unsigned {
                left / right
            } else {
                signed_left.wrapping_div(signed_right).cast_unsigned()
            }
        }
        BinaryOp::Remainder => {
            if right == 0 {
                return None;
            }
            if unsigned {
                left % right
            } else {
                signed_left.wrapping_rem(signed_right).cast_unsigned()
            }
        }
        BinaryOp::BitAnd => left & right,
        BinaryOp::BitOr => left | right,
        BinaryOp::BitXor => left ^ right,
        BinaryOp::ShiftLeft => left.wrapping_shl((right & 63) as u32),
        BinaryOp::ShiftRight => {
            let shift = (right & 63) as u32;
            if unsigned {
                left.wrapping_shr(shift)
            } else {
                signed_left.wrapping_shr(shift).cast_unsigned()
            }
        }
        BinaryOp::Equal => u64::from(left == right),
        BinaryOp::NotEqual => u64::from(left != right),
        BinaryOp::Less => u64::from(if unsigned {
            left < right
        } else {
            signed_left < signed_right
        }),
        BinaryOp::LessEqual => u64::from(if unsigned {
            left <= right
        } else {
            signed_left <= signed_right
        }),
        BinaryOp::Greater => u64::from(if unsigned {
            left > right
        } else {
            signed_left > signed_right
        }),
        BinaryOp::GreaterEqual => u64::from(if unsigned {
            left >= right
        } else {
            signed_left >= signed_right
        }),
        BinaryOp::LogicalAnd => u64::from(left != 0 && right != 0),
        BinaryOp::LogicalOr => u64::from(left != 0 || right != 0),
    };
    Some(result)
}
