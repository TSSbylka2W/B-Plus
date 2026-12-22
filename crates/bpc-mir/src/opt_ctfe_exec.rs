use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirInstr, MirVRegInfo};
use crate::opt_const::{const_u64, fold_binary, fold_cast, fold_unary, truncate};
use crate::opt_ctfe_mem::{exec_address, exec_memory};
use bpc_hir::GlobalId;
use bpc_typecheck::Ty;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Base {
    Slot(MirSlotId),
    Global(GlobalId),
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct MemLoc {
    pub base: Base,
    pub disp: i64,
}

#[derive(Default)]
pub struct State {
    pub values: HashMap<MirVReg, u64>,
    pub addrs: HashMap<MirVReg, MemLoc>,
    pub mem: HashMap<(Base, i64), u8>,
}

pub fn execute_preheader(instrs: &[MirInstr], state: &mut State, types: &[Ty]) {
    for instr in instrs {
        run_preheader_instr(instr, state, types);
    }
}

fn run_preheader_instr(instr: &MirInstr, state: &mut State, types: &[Ty]) {
    match exec_supported(instr, state, types) {
        Some(Ok(())) => {}
        Some(Err(())) | None => forget_instr(instr, state),
    }
}

pub fn execute_strict(instr: &MirInstr, state: &mut State, types: &[Ty]) -> Result<(), ()> {
    match exec_supported(instr, state, types) {
        Some(Ok(())) => Ok(()),
        Some(Err(())) | None => Err(()),
    }
}

fn forget_instr(instr: &MirInstr, state: &mut State) {
    if let Some(dest) = crate::opt::defined_vreg(instr) {
        state.values.remove(&dest);
        state.addrs.remove(&dest);
    }
    if matches!(
        instr,
        MirInstr::Store { .. }
            | MirInstr::MemCopy { .. }
            | MirInstr::Zero { .. }
            | MirInstr::Call { .. }
    ) {
        state.mem.clear();
    }
}

fn exec_supported(instr: &MirInstr, state: &mut State, types: &[Ty]) -> Option<Result<(), ()>> {
    if !is_supported(instr) {
        return None;
    }
    Some(exec_known(instr, state, types))
}

fn is_supported(instr: &MirInstr) -> bool {
    matches!(
        instr,
        MirInstr::Const { .. }
            | MirInstr::Copy { .. }
            | MirInstr::Binary { .. }
            | MirInstr::Unary { .. }
            | MirInstr::Cast { .. }
            | MirInstr::Select { .. }
            | MirInstr::SlotAddr { .. }
            | MirInstr::GlobalAddr { .. }
            | MirInstr::Offset { .. }
            | MirInstr::Index { .. }
            | MirInstr::Zero { .. }
            | MirInstr::Load { .. }
            | MirInstr::Store { .. }
            | MirInstr::MemCopy { .. }
            | MirInstr::BoundsCheck { .. }
            | MirInstr::Prefetch { .. }
    )
}

fn exec_known(instr: &MirInstr, state: &mut State, types: &[Ty]) -> Result<(), ()> {
    match instr {
        MirInstr::Const { .. }
        | MirInstr::Copy { .. }
        | MirInstr::Binary { .. }
        | MirInstr::Unary { .. }
        | MirInstr::Cast { .. }
        | MirInstr::Select { .. } => exec_value(instr, state, types),
        MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Offset { .. }
        | MirInstr::Index { .. } => exec_address(instr, state),
        MirInstr::Zero { .. }
        | MirInstr::Load { .. }
        | MirInstr::Store { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => exec_memory(instr, state),
        _ => Err(()),
    }
}

fn exec_value(instr: &MirInstr, state: &mut State, types: &[Ty]) -> Result<(), ()> {
    match instr {
        MirInstr::Const { dest, value } => {
            let Some(bits) = const_u64(value) else {
                return Err(());
            };
            state.values.insert(*dest, bits);
            Ok(())
        }
        MirInstr::Copy { dest, source } => {
            if let Some(loc) = state.addrs.get(source).copied() {
                state.addrs.insert(*dest, loc);
                Ok(())
            } else if let Some(value) = state.values.get(source).copied() {
                state.values.insert(*dest, value);
                Ok(())
            } else {
                Err(())
            }
        }
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => {
            let lhs = state.values.get(left).copied().ok_or(())?;
            let rhs = state.values.get(right).copied().ok_or(())?;
            let ty = types.get(left.index()).unwrap_or(&Ty::Any);
            let value = fold_binary(*op, lhs, rhs, ty).ok_or(())?;
            state.values.insert(*dest, value);
            Ok(())
        }
        MirInstr::Unary { dest, op, operand } => {
            let value = state.values.get(operand).copied().ok_or(())?;
            let ty = types.get(operand.index()).unwrap_or(&Ty::Any);
            let result = fold_unary(*op, value, ty).ok_or(())?;
            state.values.insert(*dest, result);
            Ok(())
        }
        MirInstr::Cast {
            dest,
            operand,
            target,
        } => {
            let value = state.values.get(operand).copied().ok_or(())?;
            let source = types.get(operand.index()).unwrap_or(&Ty::Any);
            let result = fold_cast(value, source, target).ok_or(())?;
            state.values.insert(*dest, result);
            Ok(())
        }
        MirInstr::Select {
            dest,
            condition,
            then_value,
            else_value,
        } => {
            let flag = state.values.get(condition).copied().ok_or(())?;
            let source = if flag == 0 { else_value } else { then_value };
            let value = state.values.get(source).copied().ok_or(())?;
            state.values.insert(*dest, value);
            Ok(())
        }
        _ => Err(()),
    }
}

pub fn canonical(value: u64, ty: Option<&Ty>) -> u64 {
    match ty {
        Some(Ty::Int(kind)) => truncate(value, *kind),
        Some(Ty::Bool) => u64::from(value != 0),
        _ => value,
    }
}

pub fn fresh_reg(function: &mut crate::ir::MirFunction, ty: Ty) -> MirVReg {
    let reg = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo {
        ty,
        unique: false,
        disjoint: false,
    });
    reg
}
