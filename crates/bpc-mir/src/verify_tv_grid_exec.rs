use super::call_impl;
use super::mem_impl;
use super::{Address, Launch, Machine, Root, ThreadState};
use crate::ids::MirVReg;
use crate::ir::{MirConst, MirInstr, MirTerminator};
use crate::verify_tv::eval_impl::{evaluate_binary, evaluate_cast, evaluate_unary, vreg_ty};
use bpc_hir::BuiltinFunction;
use bpc_typecheck::Ty;

pub(super) enum Step {
    Continue,
    Barrier,
    Done,
}
pub(super) fn step(
    machine: &mut Machine<'_>,
    thread: &mut ThreadState,
    launch: Launch,
) -> Option<Step> {
    let block = machine.function.blocks.get(thread.block)?.clone();
    if thread.pc < block.instrs.len() {
        let instr = block.instrs.get(thread.pc)?;
        if call_kind(instr, machine) == Some(BuiltinFunction::GpuBarrier) {
            return Some(Step::Barrier);
        }
        execute_instr(machine, thread, instr, launch)?;
        thread.pc = thread.pc.checked_add(1)?;
        return Some(Step::Continue);
    }
    let terminator = block.terminator?;
    match terminator {
        MirTerminator::Goto(target) => {
            thread.block = target.index();
            thread.pc = 0;
            Some(Step::Continue)
        }
        MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        } => {
            let flag = *thread.regs.get(condition.index())?;
            thread.block = if flag == 0 {
                else_block.index()
            } else {
                then_block.index()
            };
            thread.pc = 0;
            Some(Step::Continue)
        }
        MirTerminator::Return(value) => {
            thread.return_value = match value {
                Some(reg) => Some(*thread.regs.get(reg.index())?),
                None => None,
            };
            Some(Step::Done)
        }
        MirTerminator::Unreachable => None,
    }
}

fn call_kind(instr: &MirInstr, machine: &Machine<'_>) -> Option<BuiltinFunction> {
    let MirInstr::Call { callee, .. } = instr else {
        return None;
    };
    let id = *machine.refs.get(callee)?;
    machine.builtins.get(&id).copied()
}

fn execute_instr(
    machine: &mut Machine<'_>,
    thread: &mut ThreadState,
    instr: &MirInstr,
    launch: Launch,
) -> Option<()> {
    match instr {
        MirInstr::Const {
            dest,
            value: MirConst::Int(bits),
        } => set_value(thread, *dest, *bits),
        MirInstr::Copy { dest, source } => copy_value(thread, *dest, *source),
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => execute_binary(machine, thread, *dest, *op, *left, *right),
        MirInstr::MulHigh { dest, left, right } => {
            let first = u128::from(*thread.regs.get(left.index())?);
            let second = u128::from(*thread.regs.get(right.index())?);
            let high = u64::try_from((first * second) >> 64).ok()?;
            set_value(thread, *dest, high)
        }
        MirInstr::Unary { dest, op, operand } => {
            let value = *thread.regs.get(operand.index())?;
            set_value(thread, *dest, evaluate_unary(*op, value))
        }
        MirInstr::Cast {
            dest,
            operand,
            target,
        } => cast_value(machine, thread, *dest, *operand, target),
        MirInstr::Select {
            dest,
            condition,
            then_value,
            else_value,
        } => {
            let flag = *thread.regs.get(condition.index())?;
            let chosen = if flag == 0 { *else_value } else { *then_value };
            if let Some(address) = read_address(thread, chosen) {
                set_address(thread, *dest, address)
            } else {
                set_value(thread, *dest, *thread.regs.get(chosen.index())?)
            }
        }
        MirInstr::FuncAddr { dest, .. } => set_value(thread, *dest, 0),
        MirInstr::Call {
            dest, callee, args, ..
        } => call_impl::execute_call(machine, thread, *dest, *callee, args, launch),
        MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Offset { .. }
        | MirInstr::Index { .. }
        | MirInstr::Load { .. }
        | MirInstr::Store { .. }
        | MirInstr::Zero { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => mem_impl::execute_memory(machine, thread, instr),
        _ => None,
    }
}

fn execute_binary(
    machine: &Machine<'_>,
    thread: &mut ThreadState,
    dest: MirVReg,
    op: bpc_parser::ast::BinaryOp,
    left: MirVReg,
    right: MirVReg,
) -> Option<()> {
    let left_ty = vreg_ty(machine.function, left);
    if left_ty.is_float() {
        return None;
    }
    let unsigned = matches!(&left_ty, Ty::Int(kind) if !kind.is_signed());
    let first = *thread.regs.get(left.index())?;
    let second = *thread.regs.get(right.index())?;
    let value = evaluate_binary(op, first, second, unsigned)?;
    set_value(thread, dest, value)
}

fn copy_value(thread: &mut ThreadState, dest: MirVReg, source: MirVReg) -> Option<()> {
    if let Some(address) = read_address(thread, source) {
        return set_address(thread, dest, address);
    }
    set_value(thread, dest, *thread.regs.get(source.index())?)
}

fn cast_value(
    machine: &Machine<'_>,
    thread: &mut ThreadState,
    dest: MirVReg,
    operand: MirVReg,
    target: &Ty,
) -> Option<()> {
    if matches!(target, Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_)) {
        if let Some(address) = read_address(thread, operand) {
            return set_address(thread, dest, address);
        }
        let value = *thread.regs.get(operand.index())?;
        return set_address(
            thread,
            dest,
            Address {
                root: Root::Shared,
                offset: value.cast_signed(),
            },
        );
    }
    let source = vreg_ty(machine.function, operand);
    let value = *thread.regs.get(operand.index())?;
    let converted = evaluate_cast(value, &source, target)?;
    set_value(thread, dest, converted)
}

pub(super) fn set_value(thread: &mut ThreadState, dest: MirVReg, value: u64) -> Option<()> {
    *thread.regs.get_mut(dest.index())? = value;
    *thread.addresses.get_mut(dest.index())? = None;
    Some(())
}

pub(super) fn set_address(thread: &mut ThreadState, dest: MirVReg, address: Address) -> Option<()> {
    *thread.regs.get_mut(dest.index())? = address.offset.cast_unsigned();
    *thread.addresses.get_mut(dest.index())? = Some(address);
    Some(())
}

pub(super) fn read_address(thread: &ThreadState, reg: MirVReg) -> Option<Address> {
    thread.addresses.get(reg.index()).copied().flatten()
}
