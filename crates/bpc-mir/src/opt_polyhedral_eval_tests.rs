use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;
use std::collections::HashMap;

#[derive(Default)]
struct EvalState {
    values: HashMap<MirVReg, i64>,
    addresses: HashMap<MirVReg, (u64, i64)>,
    memory: HashMap<(u64, i64), u8>,
}

pub fn run_function(function: &MirFunction, input: u64) -> Option<(u64, u64)> {
    let mut state = EvalState::default();
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    if let Some(param) = function.params.first() {
        state.values.insert(*param, reinterpret(input));
    }
    let mut block = function.entry.index();
    for _ in 0..1_000_000_usize {
        let current = function.blocks.get(block)?;
        for instr in &current.instrs {
            step(instr, &mut state, &types)?;
        }
        match current.terminator.as_ref()? {
            MirTerminator::Goto(target) => block = target.index(),
            MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                let flag = state.values.get(condition).copied().unwrap_or(0);
                block = if flag != 0 {
                    then_block.index()
                } else {
                    else_block.index()
                };
            }
            MirTerminator::Return(Some(value)) => {
                let result = state.values.get(value).copied().unwrap_or(0);
                return Some((encoded(result), 0));
            }
            MirTerminator::Return(None) => return Some((0, 0)),
            MirTerminator::Unreachable => return None,
        }
    }
    None
}

fn reinterpret(value: u64) -> i64 {
    i64::from_ne_bytes(value.to_ne_bytes())
}

fn encoded(value: i64) -> u64 {
    u64::from_ne_bytes(value.to_ne_bytes())
}

fn step(instr: &MirInstr, state: &mut EvalState, types: &[Ty]) -> Option<()> {
    match instr {
        MirInstr::Const {
            dest,
            value: MirConst::Int(bits),
        } => {
            state.values.insert(*dest, reinterpret(*bits));
        }
        MirInstr::Copy { dest, source } => {
            if let Some(address) = state.addresses.get(source).copied() {
                state.addresses.insert(*dest, address);
            } else {
                let value = *state.values.get(source)?;
                state.values.insert(*dest, value);
            }
        }
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => {
            let first = *state.values.get(left)?;
            let second = *state.values.get(right)?;
            let unsigned = matches!(
                types.get(left.index()),
                Some(Ty::Int(kind)) if !kind.is_signed()
            );
            state
                .values
                .insert(*dest, evaluate_binary(*op, first, second, unsigned)?);
        }
        MirInstr::MulHigh { dest, left, right } => {
            let lhs = state.values.get(left)?.cast_unsigned();
            let rhs = state.values.get(right)?.cast_unsigned();
            let high = ((u128::from(lhs) * u128::from(rhs)) >> 64) as u64;
            state.values.insert(*dest, high.cast_signed());
        }
        MirInstr::Unary { dest, op, operand } => {
            let value = *state.values.get(operand)?;
            let result = match op {
                UnaryOp::Negate => value.wrapping_neg(),
                UnaryOp::Not => i64::from(value == 0),
                UnaryOp::BitNot => !value,
                _ => return None,
            };
            state.values.insert(*dest, result);
        }
        MirInstr::Select {
            dest,
            condition,
            then_value,
            else_value,
        } => {
            let flag = *state.values.get(condition)?;
            let chosen = if flag != 0 { then_value } else { else_value };
            state.values.insert(*dest, *state.values.get(chosen)?);
        }
        _ => step_memory(instr, state)?,
    }
    Some(())
}

fn evaluate_binary(op: BinaryOp, first: i64, second: i64, unsigned: bool) -> Option<i64> {
    let unsigned_first = first.cast_unsigned();
    let unsigned_second = second.cast_unsigned();
    let value = match op {
        BinaryOp::Add => first.wrapping_add(second),
        BinaryOp::Subtract => first.wrapping_sub(second),
        BinaryOp::Multiply => first.wrapping_mul(second),
        BinaryOp::Divide if unsigned => {
            if unsigned_second == 0 {
                return None;
            }
            (unsigned_first / unsigned_second).cast_signed()
        }
        BinaryOp::Divide => first.checked_div(second)?,
        BinaryOp::Remainder if unsigned => {
            if unsigned_second == 0 {
                return None;
            }
            (unsigned_first % unsigned_second).cast_signed()
        }
        BinaryOp::Remainder => first.checked_rem(second)?,
        BinaryOp::Less if unsigned => i64::from(unsigned_first < unsigned_second),
        BinaryOp::LessEqual if unsigned => i64::from(unsigned_first <= unsigned_second),
        BinaryOp::Greater if unsigned => i64::from(unsigned_first > unsigned_second),
        BinaryOp::GreaterEqual if unsigned => i64::from(unsigned_first >= unsigned_second),
        BinaryOp::Less => i64::from(first < second),
        BinaryOp::LessEqual => i64::from(first <= second),
        BinaryOp::Greater => i64::from(first > second),
        BinaryOp::GreaterEqual => i64::from(first >= second),
        BinaryOp::Equal => i64::from(first == second),
        BinaryOp::NotEqual => i64::from(first != second),
        BinaryOp::LogicalAnd => i64::from(first != 0 && second != 0),
        BinaryOp::LogicalOr => i64::from(first != 0 || second != 0),
        BinaryOp::BitAnd => first & second,
        BinaryOp::BitOr => first | second,
        BinaryOp::BitXor => first ^ second,
        BinaryOp::ShiftLeft => first.wrapping_shl(u32::try_from(second & 63).ok()?),
        BinaryOp::ShiftRight if unsigned => unsigned_first
            .wrapping_shr(u32::try_from(second & 63).ok()?)
            .cast_signed(),
        BinaryOp::ShiftRight => first.wrapping_shr(u32::try_from(second & 63).ok()?),
    };
    Some(value)
}

fn step_memory(instr: &MirInstr, state: &mut EvalState) -> Option<()> {
    match instr {
        MirInstr::SlotAddr { dest, slot } => {
            let root = u64::try_from(slot.index()).ok()?;
            state.addresses.insert(*dest, (root, 0));
        }
        MirInstr::Offset { dest, base, bytes } => {
            let (root, displacement) = *state.addresses.get(base)?;
            state
                .addresses
                .insert(*dest, (root, displacement.checked_add(*bytes)?));
        }
        MirInstr::Index {
            dest,
            base,
            index,
            scale,
        } => {
            let (root, displacement) = *state.addresses.get(base)?;
            let value = *state.values.get(index)?;
            let delta = value.checked_mul(i64::from(*scale))?;
            state
                .addresses
                .insert(*dest, (root, displacement.checked_add(delta)?));
        }
        MirInstr::Zero { address, bytes } => {
            let (root, displacement) = *state.addresses.get(address)?;
            for offset in 0..*bytes {
                let delta = i64::try_from(offset).ok()?;
                let key = (root, displacement.checked_add(delta)?);
                state.memory.insert(key, 0);
            }
        }
        MirInstr::Load { dest, address, ty } => {
            let location = *state.addresses.get(address)?;
            if ty.is_scalar() {
                let value = read_word(state, location)?;
                state.values.insert(*dest, reinterpret(value));
            } else {
                state.addresses.insert(*dest, location);
            }
        }
        MirInstr::Store { address, value, ty } => {
            if !ty.is_scalar() {
                return None;
            }
            let location = *state.addresses.get(address)?;
            let bits = encoded(*state.values.get(value)?);
            write_word(state, location, bits);
        }
        MirInstr::MemCopy {
            dest,
            source,
            bytes,
        } => {
            let target = *state.addresses.get(dest)?;
            let origin = *state.addresses.get(source)?;
            let mut copied = Vec::new();
            for offset in 0..*bytes {
                let delta = i64::try_from(offset).ok()?;
                let key = (origin.0, origin.1.checked_add(delta)?);
                copied.push((delta, state.memory.get(&key).copied().unwrap_or(0)));
            }
            for (delta, byte) in copied {
                let key = (target.0, target.1.checked_add(delta)?);
                state.memory.insert(key, byte);
            }
        }
        MirInstr::BoundsCheck { index, length } => {
            let value = *state.values.get(index)?;
            let limit = *state.values.get(length)?;
            if value < 0 || value >= limit {
                return None;
            }
        }
        MirInstr::Prefetch { .. } => {}
        _ => return None,
    }
    Some(())
}

fn read_word(state: &EvalState, location: (u64, i64)) -> Option<u64> {
    let mut bits = 0_u64;
    for offset in 0..8_i64 {
        let key = (location.0, location.1.checked_add(offset)?);
        let byte = state.memory.get(&key).copied().unwrap_or(0);
        let shift = u32::try_from(offset.checked_mul(8)?).ok()?;
        bits |= u64::from(byte) << shift;
    }
    Some(bits)
}

fn write_word(state: &mut EvalState, location: (u64, i64), bits: u64) {
    for offset in 0..8_i64 {
        let key = (location.0, location.1.wrapping_add(offset));
        let shift = u32::try_from(offset.wrapping_mul(8)).unwrap_or(0);
        let byte = u8::try_from((bits >> shift) & 0xff).unwrap_or(0);
        state.memory.insert(key, byte);
    }
}
