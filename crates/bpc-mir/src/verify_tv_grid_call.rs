use super::exec_impl::{read_address, set_address, set_value};
use super::mem_impl::{load_typed, store_typed};
use super::{Address, BLOCK_X, Launch, Machine, Root, ThreadState};
use crate::ids::MirVReg;
use bpc_hir::BuiltinFunction;
use bpc_typecheck::{IntKind, Ty};

pub(super) fn execute_call(
    machine: &mut Machine<'_>,
    thread: &mut ThreadState,
    dest: Option<MirVReg>,
    callee: MirVReg,
    args: &[MirVReg],
    launch: Launch,
) -> Option<()> {
    let id = *machine.refs.get(&callee)?;
    let kind = *machine.builtins.get(&id)?;
    match kind {
        BuiltinFunction::GpuThreadX => assign(thread, dest, launch.thread_x),
        BuiltinFunction::GpuThreadY => assign(thread, dest, launch.thread_y),
        BuiltinFunction::GpuThreadZ => assign(thread, dest, launch.thread_z),
        BuiltinFunction::GpuBlockX => assign(thread, dest, launch.block_x),
        BuiltinFunction::GpuBlockY | BuiltinFunction::GpuBlockZ | BuiltinFunction::GpuClock => {
            assign(thread, dest, 0)
        }
        BuiltinFunction::GpuBlockDimX => assign(thread, dest, BLOCK_X),
        BuiltinFunction::GpuBlockDimY
        | BuiltinFunction::GpuBlockDimZ
        | BuiltinFunction::GpuGridDimY
        | BuiltinFunction::GpuGridDimZ => assign(thread, dest, 1),
        BuiltinFunction::GpuGridDimX => assign(thread, dest, 2),
        BuiltinFunction::GpuGlobalId => {
            let value = launch
                .block_x
                .checked_mul(BLOCK_X)?
                .checked_add(launch.thread_x)?;
            assign(thread, dest, value)
        }
        BuiltinFunction::GpuSharedBase => dest.map_or(Some(()), |reg| {
            set_address(
                thread,
                reg,
                Address {
                    root: Root::Shared,
                    offset: 0,
                },
            )
        }),
        BuiltinFunction::GpuPopc => {
            let value = arg(thread, args, 0)?;
            assign(thread, dest, u64::from(value.count_ones()))
        }
        BuiltinFunction::GpuDp4a => {
            let first = arg(thread, args, 0)?;
            let second = arg(thread, args, 1)?;
            let third = arg(thread, args, 2)?;
            assign(thread, dest, dp4a(first, second, third)?)
        }
        BuiltinFunction::GpuAtomicAddI64 => atomic_add(machine, thread, dest, args),
        BuiltinFunction::GpuAtomicCasI64 => atomic_cas(machine, thread, dest, args),
        _ => None,
    }
}

fn assign(thread: &mut ThreadState, dest: Option<MirVReg>, value: u64) -> Option<()> {
    if let Some(dest) = dest {
        set_value(thread, dest, value)?;
    }
    Some(())
}

fn arg(thread: &ThreadState, args: &[MirVReg], index: usize) -> Option<u64> {
    let reg = args.get(index)?;
    thread.regs.get(reg.index()).copied()
}

fn dp4a(first: u64, second: u64, third: u64) -> Option<u64> {
    let word_a = u32::try_from(first & 0xffff_ffff).ok()?;
    let word_b = u32::try_from(second & 0xffff_ffff).ok()?;
    let acc_raw = u32::try_from(third & 0xffff_ffff).ok()?;
    let acc = if acc_raw >= 0x8000_0000 {
        i64::from(acc_raw) - 0x1_0000_0000
    } else {
        i64::from(acc_raw)
    };
    let mut sum = acc;
    for lane in 0..4_u32 {
        let lane_a = signed_lane(word_a, lane)?;
        let lane_b = signed_lane(word_b, lane)?;
        sum = sum.checked_add(lane_a.checked_mul(lane_b)?)?;
    }
    Some(sum.cast_unsigned())
}

fn signed_lane(word: u32, lane: u32) -> Option<i64> {
    let shift = lane.checked_mul(8)?;
    let byte = (word >> shift) & 0xff;
    let value = i64::from(byte);
    Some(if value >= 128 { value - 256 } else { value })
}

fn atomic_add(
    machine: &mut Machine<'_>,
    thread: &mut ThreadState,
    dest: Option<MirVReg>,
    args: &[MirVReg],
) -> Option<()> {
    let address = call_address(thread, *args.first()?)?;
    let delta = arg(thread, args, 1)?;
    let ty = Ty::Int(IntKind::I64);
    let old = load_typed(machine, thread, address, &ty)?;
    let value = old.wrapping_add(delta);
    store_typed(machine, thread, address, value, &ty)?;
    assign(thread, dest, old)
}

fn atomic_cas(
    machine: &mut Machine<'_>,
    thread: &mut ThreadState,
    dest: Option<MirVReg>,
    args: &[MirVReg],
) -> Option<()> {
    let address = call_address(thread, *args.first()?)?;
    let compare = arg(thread, args, 1)?;
    let replacement = arg(thread, args, 2)?;
    let ty = Ty::Int(IntKind::I64);
    let old = load_typed(machine, thread, address, &ty)?;
    if old == compare {
        store_typed(machine, thread, address, replacement, &ty)?;
    }
    assign(thread, dest, old)
}

fn call_address(thread: &ThreadState, reg: MirVReg) -> Option<Address> {
    if let Some(address) = read_address(thread, reg) {
        return Some(address);
    }
    let value = *thread.regs.get(reg.index())?;
    Some(Address {
        root: Root::Shared,
        offset: value.cast_signed(),
    })
}
