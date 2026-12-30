use crate::error::VmError;
use crate::exec::Vm;
use crate::memory_ops::{
    mem_alloc, mem_const_eq, mem_copy, mem_free_secret, mem_mark_secret, mem_read_i64, mem_read_u8,
    mem_set, mem_write_i64, mem_write_u8,
};
use crate::stdlib_extra::{
    atomic_add, atomic_cas, checksum32, futex_wait, futex_wake, i64_to_string, mutex_lock,
    mutex_unlock, read_i64, read_line, str_concat,
};
use bpc_hir::BuiltinFunction;

pub fn builtin(vm: &mut Vm<'_>, kind: BuiltinFunction, args: &[u64]) -> Result<u64, VmError> {
    let value = match kind {
        BuiltinFunction::PrintBool => {
            let value = args.first().copied().unwrap_or(0);
            let text: &[u8] = if value == 0 { b"false" } else { b"true" };
            vm.output.extend_from_slice(text);
            vm.output.push(b'\n');
            return Ok(0);
        }
        BuiltinFunction::Strlen => {
            let address = arg(args, 0)?;
            let bytes = vm.memory.c_string(address)?;
            u64::try_from(bytes.len()).unwrap_or(u64::MAX)
        }
        BuiltinFunction::Strcmp => {
            let left = vm.memory.c_string(arg(args, 0)?)?;
            let right = vm.memory.c_string(arg(args, 1)?)?;
            compare_bytes(&left, &right).cast_unsigned()
        }
        BuiltinFunction::AbsI64 => arg(args, 0)?.cast_signed().wrapping_abs().cast_unsigned(),
        BuiltinFunction::CtzI64 => u64::from(arg(args, 0)?.trailing_zeros()),
        BuiltinFunction::MinI64 => arg(args, 0)?
            .cast_signed()
            .min(arg(args, 1)?.cast_signed())
            .cast_unsigned(),
        BuiltinFunction::MaxI64 => arg(args, 0)?
            .cast_signed()
            .max(arg(args, 1)?.cast_signed())
            .cast_unsigned(),
        BuiltinFunction::CheckedAddI64 => arg(args, 0)?
            .cast_signed()
            .wrapping_add(arg(args, 1)?.cast_signed())
            .cast_unsigned(),
        BuiltinFunction::CheckedAddI64Ok => u64::from(
            arg(args, 0)?
                .cast_signed()
                .checked_add(arg(args, 1)?.cast_signed())
                .is_some(),
        ),
        BuiltinFunction::CheckedMulI64 => arg(args, 0)?
            .cast_signed()
            .wrapping_mul(arg(args, 1)?.cast_signed())
            .cast_unsigned(),
        BuiltinFunction::CheckedMulI64Ok => u64::from(
            arg(args, 0)?
                .cast_signed()
                .checked_mul(arg(args, 1)?.cast_signed())
                .is_some(),
        ),
        BuiltinFunction::SaturatingAddI64 => arg(args, 0)?
            .cast_signed()
            .saturating_add(arg(args, 1)?.cast_signed())
            .cast_unsigned(),
        BuiltinFunction::SaturatingMulI64 => arg(args, 0)?
            .cast_signed()
            .saturating_mul(arg(args, 1)?.cast_signed())
            .cast_unsigned(),
        BuiltinFunction::ReadI64 => read_i64(vm),
        BuiltinFunction::ReadLine => read_line(vm)?,
        BuiltinFunction::MemAlloc | BuiltinFunction::MemAllocZeroed => mem_alloc(vm, args)?,
        BuiltinFunction::MemFreeSecret => mem_free_secret(vm, args)?,
        BuiltinFunction::MemMarkSecret => mem_mark_secret(args),
        BuiltinFunction::MemConstEq | BuiltinFunction::SecretEqCt => mem_const_eq(vm, args)?,
        BuiltinFunction::MemFree
        | BuiltinFunction::AtomicFence
        | BuiltinFunction::CpuPause
        | BuiltinFunction::CapNet
        | BuiltinFunction::CapNetRaw
        | BuiltinFunction::CapNetLocal
        | BuiltinFunction::CapFs
        | BuiltinFunction::CapGlobal
        | BuiltinFunction::CapFfi
        | BuiltinFunction::CapProc
        | BuiltinFunction::MutexRank
        | BuiltinFunction::NonceConsume
        | BuiltinFunction::PinCurrentThread => 0,
        _ => return extended(vm, kind, args),
    };
    Ok(value)
}

fn extended(vm: &mut Vm<'_>, kind: BuiltinFunction, args: &[u64]) -> Result<u64, VmError> {
    let value = match kind {
        BuiltinFunction::SanitizeString
        | BuiltinFunction::SanitizeI64
        | BuiltinFunction::FuncAddr => arg(args, 0)?,
        BuiltinFunction::CsprngFill => super::stdlib_perf::csprng_fill(vm, args)?,
        BuiltinFunction::MutexLock => mutex_lock(vm, args)?,
        BuiltinFunction::MutexUnlock => mutex_unlock(vm, args)?,
        BuiltinFunction::FutexWait => futex_wait(vm, args)?,
        BuiltinFunction::FutexWake => futex_wake(args)?,
        BuiltinFunction::MemCopy => mem_copy(vm, args)?,
        BuiltinFunction::MemSet => mem_set(vm, args)?,
        BuiltinFunction::MemReadU8 => mem_read_u8(vm, args)?,
        BuiltinFunction::MemWriteU8 => mem_write_u8(vm, args)?,
        BuiltinFunction::MemReadI64 => mem_read_i64(vm, args)?,
        BuiltinFunction::MemWriteI64 => mem_write_i64(vm, args)?,
        BuiltinFunction::MemFindHeaderEnd => super::stdlib_perf::find_header_end(vm, args)?,
        BuiltinFunction::TaintSliceChecked => super::stdlib_perf::taint_slice_checked(args),
        BuiltinFunction::MonotonicMs => super::services::clock_now(vm),
        BuiltinFunction::MemFindPattern => super::stdlib_perf::find_pattern(vm, args)?,
        BuiltinFunction::StrFindByte => super::stdlib_perf::find_str_byte(vm, args)?,
        BuiltinFunction::MemChecksum32 => checksum32(vm, args)?,
        BuiltinFunction::StrConcat => str_concat(vm, args)?,
        BuiltinFunction::I64ToString => i64_to_string(vm, args)?,
        BuiltinFunction::AtomicLoad => vm.memory.load(arg(args, 0)?)?,
        BuiltinFunction::AtomicStore => {
            let address = arg(args, 0)?;
            let value = arg(args, 1)?;
            vm.memory.write_bytes(address, &value.to_le_bytes())?;
            value
        }
        BuiltinFunction::AtomicAdd => atomic_add(vm, args)?,
        BuiltinFunction::AtomicCas => atomic_cas(vm, args)?,
        BuiltinFunction::Assert => {
            if arg(args, 0)? == 0 {
                return Err(VmError::new("assertion failed"));
            }
            0
        }
        BuiltinFunction::ThreadSpawn | BuiltinFunction::ThreadJoin => {
            return crate::threads::builtin(vm, kind, args);
        }
        BuiltinFunction::DllOpen | BuiltinFunction::DllSym | BuiltinFunction::CCall => {
            return Err(VmError::new(
                "native FFI is forbidden and unavailable in the VM",
            ));
        }
        _ => {
            return Err(VmError::new(
                "non-stdlib builtin reached standard library runtime",
            ));
        }
    };
    Ok(value)
}

pub fn arg(args: &[u64], index: usize) -> Result<u64, VmError> {
    args.get(index)
        .copied()
        .ok_or_else(|| VmError::new("missing standard library builtin argument"))
}

fn compare_bytes(left: &[u8], right: &[u8]) -> i64 {
    for (a, b) in left.iter().zip(right.iter()) {
        if a < b {
            return -1;
        }
        if a > b {
            return 1;
        }
    }
    match left.len().cmp(&right.len()) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}
