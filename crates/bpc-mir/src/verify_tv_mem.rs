use crate::ir::MirInstr;
use bpc_typecheck::Ty;

use super::{Addr, MAX_MEM_OP, State, set_address, set_value};

pub(super) fn execute_memory(instr: &MirInstr, state: &mut State) -> Option<()> {
    match instr {
        MirInstr::SlotAddr { dest, slot } => {
            let root = u64::try_from(slot.index()).ok()?;
            set_address(
                state,
                *dest,
                Addr {
                    root,
                    offset: 0,
                },
            )?;
        }
        MirInstr::Offset { dest, base, bytes } => {
            let base_addr = read_address(state, *base)?;
            let address = Addr {
                root: base_addr.root,
                offset: base_addr.offset.checked_add(*bytes)?,
            };
            set_address(state, *dest, address)?;
        }
        MirInstr::Index {
            dest,
            base,
            index,
            scale,
        } => {
            let base_addr = read_address(state, *base)?;
            let value = state.regs.get(index.index()).copied()?.cast_signed();
            let delta = value.checked_mul(i64::from(*scale))?;
            let address = Addr {
                root: base_addr.root,
                offset: base_addr.offset.checked_add(delta)?,
            };
            set_address(state, *dest, address)?;
        }
        MirInstr::Load { dest, address, ty } => {
            let base = read_address(state, *address)?;
            let value = load_typed(state, base, ty)?;
            set_value(state, *dest, value)?;
        }
        MirInstr::Store { address, value, ty } => {
            let base = read_address(state, *address)?;
            let bits = state.regs.get(value.index()).copied()?;
            store_typed(state, base, bits, ty)?;
        }
        MirInstr::Zero { address, bytes } => {
            let base = read_address(state, *address)?;
            let count = usize::try_from(*bytes).ok()?;
            if *bytes > MAX_MEM_OP {
                return None;
            }
            for offset in 0..count {
                let delta = i64::try_from(offset).ok()?;
                let key = (base.root, base.offset.checked_add(delta)?);
                state.memory.insert(key, 0);
            }
        }
        MirInstr::MemCopy {
            dest,
            source,
            bytes,
        } => {
            let target = read_address(state, *dest)?;
            let origin = read_address(state, *source)?;
            if *bytes > MAX_MEM_OP {
                return None;
            }
            let count = usize::try_from(*bytes).ok()?;
            let mut copied = Vec::with_capacity(count);
            for offset in 0..count {
                let delta = i64::try_from(offset).ok()?;
                let key = (origin.root, origin.offset.checked_add(delta)?);
                let byte = state.memory.get(&key).copied().unwrap_or(0);
                copied.push((delta, byte));
            }
            for (delta, byte) in copied {
                let key = (target.root, target.offset.checked_add(delta)?);
                state.memory.insert(key, byte);
            }
        }
        MirInstr::BoundsCheck { index, length } => {
            let value = state.regs.get(index.index()).copied()?;
            let bound = state.regs.get(length.index()).copied()?;
            if value >= bound {
                return None;
            }
        }
        MirInstr::Prefetch { .. } => {}
        _ => return None,
    }
    Some(())
}

fn read_address(state: &State, reg: crate::ids::MirVReg) -> Option<Addr> {
    state
        .addresses
        .get(reg.index())
        .copied()
        .flatten()
}

fn load_typed(state: &State, address: Addr, ty: &Ty) -> Option<u64> {
    if ty.is_float() {
        return None;
    }
    let size = ty.scalar_size()?;
    let count = usize::try_from(size).ok()?;
    let mut value = 0_u64;
    for offset in 0..count {
        let delta = i64::try_from(offset).ok()?;
        let key = (address.root, address.offset.checked_add(delta)?);
        let byte = state.memory.get(&key).copied().unwrap_or(0);
        let shift = u32::try_from(offset.checked_mul(8)?).ok()?;
        value |= u64::from(byte) << shift;
    }
    if ty.scalar_is_signed() && count < 8 {
        let shift = u32::try_from((8 - count).checked_mul(8)?).ok()?;
        value = ((value << shift).cast_signed() >> shift).cast_unsigned();
    }
    Some(value)
}

fn store_typed(state: &mut State, address: Addr, value: u64, ty: &Ty) -> Option<()> {
    if ty.is_float() {
        return None;
    }
    let size = ty.scalar_size()?;
    let count = usize::try_from(size).ok()?;
    let bytes = value.to_le_bytes();
    for offset in 0..count {
        let delta = i64::try_from(offset).ok()?;
        let key = (address.root, address.offset.checked_add(delta)?);
        let byte = *bytes.get(offset)?;
        state.memory.insert(key, byte);
    }
    Some(())
}
