use crate::ir::MirInstr;
use crate::opt_ctfe_exec::{Base, MemLoc, State, canonical};
use bpc_typecheck::Ty;

pub fn exec_address(instr: &MirInstr, state: &mut State) -> Result<(), ()> {
    match instr {
        MirInstr::SlotAddr { dest, slot } => {
            state.addrs.insert(
                *dest,
                MemLoc {
                    base: Base::Slot(*slot),
                    disp: 0,
                },
            );
            Ok(())
        }
        MirInstr::GlobalAddr { dest, global } => {
            state.addrs.insert(
                *dest,
                MemLoc {
                    base: Base::Global(*global),
                    disp: 0,
                },
            );
            Ok(())
        }
        MirInstr::Offset { dest, base, bytes } => {
            let loc = state.addrs.get(base).copied().ok_or(())?;
            let disp = loc.disp.checked_add(*bytes).ok_or(())?;
            state.addrs.insert(
                *dest,
                MemLoc {
                    base: loc.base,
                    disp,
                },
            );
            Ok(())
        }
        MirInstr::Index {
            dest,
            base,
            index,
            scale,
        } => {
            let loc = state.addrs.get(base).copied().ok_or(())?;
            let index = state.values.get(index).copied().ok_or(())?;
            let delta = index.wrapping_mul(u64::from(*scale)).cast_signed();
            let disp = loc.disp.checked_add(delta).ok_or(())?;
            state.addrs.insert(
                *dest,
                MemLoc {
                    base: loc.base,
                    disp,
                },
            );
            Ok(())
        }
        _ => Err(()),
    }
}

pub fn exec_memory(instr: &MirInstr, state: &mut State) -> Result<(), ()> {
    match instr {
        MirInstr::Zero { address, bytes } => {
            let loc = state.addrs.get(address).copied().ok_or(())?;
            for offset in 0..*bytes {
                let delta = i64::try_from(offset).map_err(|_| ())?;
                let key = (loc.base, loc.disp.checked_add(delta).ok_or(())?);
                state.mem.insert(key, 0);
            }
            Ok(())
        }
        MirInstr::Load { dest, address, ty } => {
            let loc = state.addrs.get(address).copied().ok_or(())?;
            let size = checked_size(ty)?;
            if size > 8 {
                return Err(());
            }
            let mut bits = 0_u64;
            for offset in 0..size {
                let delta = i64::try_from(offset).map_err(|_| ())?;
                let key = (loc.base, loc.disp.checked_add(delta).ok_or(())?);
                let byte = *state.mem.get(&key).ok_or(())?;
                bits |= u64::from(byte) << (offset * 8);
            }
            let value = canonical(bits, Some(ty));
            state.values.insert(*dest, value);
            Ok(())
        }
        MirInstr::Store { address, value, ty } => {
            let loc = state.addrs.get(address).copied().ok_or(())?;
            let bits = state.values.get(value).copied().ok_or(())?;
            let size = checked_size(ty)?;
            if size > 8 {
                return Err(());
            }
            for offset in 0..size {
                let delta = i64::try_from(offset).map_err(|_| ())?;
                let key = (loc.base, loc.disp.checked_add(delta).ok_or(())?);
                let byte = ((bits >> (offset * 8)) & 0xff) as u8;
                state.mem.insert(key, byte);
            }
            Ok(())
        }
        MirInstr::MemCopy {
            dest,
            source,
            bytes,
        } => {
            let dest = state.addrs.get(dest).copied().ok_or(())?;
            let source = state.addrs.get(source).copied().ok_or(())?;
            let mut copied = Vec::new();
            for offset in 0..*bytes {
                let delta = i64::try_from(offset).map_err(|_| ())?;
                let key = (source.base, source.disp.checked_add(delta).ok_or(())?);
                copied.push((delta, *state.mem.get(&key).ok_or(())?));
            }
            for (delta, byte) in copied {
                let key = (dest.base, dest.disp.checked_add(delta).ok_or(())?);
                state.mem.insert(key, byte);
            }
            Ok(())
        }
        MirInstr::BoundsCheck { index, length } => {
            let value = state.values.get(index).copied().ok_or(())?;
            let limit = state.values.get(length).copied().ok_or(())?;
            if value >= limit {
                return Err(());
            }
            Ok(())
        }
        MirInstr::Prefetch { .. } => Ok(()),
        _ => Err(()),
    }
}

fn checked_size(ty: &Ty) -> Result<usize, ()> {
    if ty.is_float() {
        return Err(());
    }
    let bytes = ty.fixed_bytes().ok_or(())?;
    if bytes > 8 {
        return Err(());
    }
    usize::try_from(bytes).map_err(|_| ())
}
