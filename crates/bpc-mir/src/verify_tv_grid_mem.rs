use super::exec_impl::{read_address, set_address, set_value};
use super::support_impl::MAX_MEM_OP;
use super::{Address, Machine, Root, ThreadState};
use crate::ir::MirInstr;
use bpc_typecheck::Ty;

pub(super) fn execute_memory(
    machine: &mut Machine<'_>,
    thread: &mut ThreadState,
    instr: &MirInstr,
) -> Option<()> {
    match instr {
        MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Offset { .. }
        | MirInstr::Index { .. } => execute_address(machine, thread, instr),
        MirInstr::Load { .. }
        | MirInstr::Store { .. }
        | MirInstr::Zero { .. }
        | MirInstr::MemCopy { .. } => execute_data(machine, thread, instr),
        MirInstr::BoundsCheck { index, length } => {
            let value = *thread.regs.get(index.index())?;
            let bound = *thread.regs.get(length.index())?;
            if value >= bound {
                return None;
            }
            Some(())
        }
        MirInstr::Prefetch { .. } => Some(()),
        _ => None,
    }
}

fn execute_address(
    machine: &Machine<'_>,
    thread: &mut ThreadState,
    instr: &MirInstr,
) -> Option<()> {
    match instr {
        MirInstr::SlotAddr { dest, slot } => {
            if slot.index() >= machine.function.slots.len() {
                return None;
            }
            set_address(
                thread,
                *dest,
                Address {
                    root: Root::Slot(slot.index()),
                    offset: 0,
                },
            )
        }
        MirInstr::GlobalAddr { dest, global } => {
            if global.index() >= machine.globals.len() {
                return None;
            }
            set_address(
                thread,
                *dest,
                Address {
                    root: Root::Global(global.index()),
                    offset: 0,
                },
            )
        }
        MirInstr::Offset { dest, base, bytes } => {
            let base_address = read_address(thread, *base)?;
            set_address(
                thread,
                *dest,
                Address {
                    root: base_address.root,
                    offset: base_address.offset.checked_add(*bytes)?,
                },
            )
        }
        MirInstr::Index {
            dest,
            base,
            index,
            scale,
        } => {
            let base_address = read_address(thread, *base)?;
            let value = thread.regs.get(index.index())?.cast_signed();
            let delta = value.checked_mul(i64::from(*scale))?;
            set_address(
                thread,
                *dest,
                Address {
                    root: base_address.root,
                    offset: base_address.offset.checked_add(delta)?,
                },
            )
        }
        _ => None,
    }
}

fn execute_data(
    machine: &mut Machine<'_>,
    thread: &mut ThreadState,
    instr: &MirInstr,
) -> Option<()> {
    match instr {
        MirInstr::Load {
            dest,
            address,
            ty,
        } => {
            let base = read_address(thread, *address)?;
            let value = load_typed(machine, thread, base, ty)?;
            set_value(thread, *dest, value)
        }
        MirInstr::Store {
            address,
            value,
            ty,
        } => {
            let base = read_address(thread, *address)?;
            let bits = *thread.regs.get(value.index())?;
            store_typed(machine, thread, base, bits, ty)
        }
        MirInstr::Zero { address, bytes } => {
            let base = read_address(thread, *address)?;
            if *bytes > MAX_MEM_OP {
                return None;
            }
            let count = usize::try_from(*bytes).ok()?;
            for offset in 0..count {
                let delta = i64::try_from(offset).ok()?;
                write_byte(machine, thread, base, delta, 0)?;
            }
            Some(())
        }
        MirInstr::MemCopy {
            dest,
            source,
            bytes,
        } => {
            let target = read_address(thread, *dest)?;
            let origin = read_address(thread, *source)?;
            if *bytes > MAX_MEM_OP {
                return None;
            }
            let count = usize::try_from(*bytes).ok()?;
            let mut copied = Vec::with_capacity(count);
            for offset in 0..count {
                let delta = i64::try_from(offset).ok()?;
                copied.push((delta, read_byte(machine, thread, origin, delta)?));
            }
            for (delta, byte) in copied {
                write_byte(machine, thread, target, delta, byte)?;
            }
            Some(())
        }
        _ => None,
    }
}

pub(super) fn load_typed(
    machine: &Machine<'_>,
    thread: &ThreadState,
    address: Address,
    ty: &Ty,
) -> Option<u64> {
    if ty.is_float() {
        return None;
    }
    let size = usize::try_from(ty.scalar_size()?).ok()?;
    if size == 0 || size > 8 {
        return None;
    }
    let mut value = 0_u64;
    for offset in 0..size {
        let delta = i64::try_from(offset).ok()?;
        let byte = read_byte(machine, thread, address, delta)?;
        let shift = u32::try_from(offset.checked_mul(8)?).ok()?;
        value |= u64::from(byte) << shift;
    }
    if ty.scalar_is_signed() && size < 8 {
        let shift = u32::try_from((8 - size).checked_mul(8)?).ok()?;
        value = ((value << shift).cast_signed() >> shift).cast_unsigned();
    }
    Some(value)
}

pub(super) fn store_typed(
    machine: &mut Machine<'_>,
    thread: &mut ThreadState,
    address: Address,
    value: u64,
    ty: &Ty,
) -> Option<()> {
    if ty.is_float() {
        return None;
    }
    let size = usize::try_from(ty.scalar_size()?).ok()?;
    if size == 0 || size > 8 {
        return None;
    }
    let bytes = value.to_le_bytes();
    for offset in 0..size {
        let delta = i64::try_from(offset).ok()?;
        let byte = *bytes.get(offset)?;
        write_byte(machine, thread, address, delta, byte)?;
    }
    Some(())
}

fn read_byte(
    machine: &Machine<'_>,
    thread: &ThreadState,
    address: Address,
    delta: i64,
) -> Option<u8> {
    let offset = address.offset.checked_add(delta)?;
    let index = usize::try_from(offset).ok()?;
    match address.root {
        Root::Param(id) => machine.params.get(id)?.get(index).copied(),
        Root::Global(id) => machine.globals.get(id)?.get(index).copied(),
        Root::Shared => machine.shared.get(index).copied(),
        Root::Slot(id) => thread.slots.get(id)?.get(index).copied(),
    }
}

fn write_byte(
    machine: &mut Machine<'_>,
    thread: &mut ThreadState,
    address: Address,
    delta: i64,
    value: u8,
) -> Option<()> {
    let offset = address.offset.checked_add(delta)?;
    let index = usize::try_from(offset).ok()?;
    match address.root {
        Root::Param(id) => *machine.params.get_mut(id)?.get_mut(index)? = value,
        Root::Global(id) => *machine.globals.get_mut(id)?.get_mut(index)? = value,
        Root::Shared => *machine.shared.get_mut(index)? = value,
        Root::Slot(id) => *thread.slots.get_mut(id)?.get_mut(index)? = value,
    }
    Some(())
}
