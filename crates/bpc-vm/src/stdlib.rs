use crate::error::VmError;
use crate::exec::Vm;
use crate::memory_ops::{
    mem_alloc, mem_const_eq, mem_copy, mem_free_secret, mem_mark_secret, mem_read_i64, mem_read_u8,
    mem_set, mem_write_i64, mem_write_u8, non_negative_len,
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
        BuiltinFunction::MonotonicMs => super::stdlib_perf::monotonic_ms(),
        BuiltinFunction::MemFindPattern => super::stdlib_perf::find_pattern(vm, args)?,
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

fn read_i64(vm: &mut Vm<'_>) -> u64 {
    let bytes = vm.input;
    let start = vm.input_pos.min(bytes.len());
    let mut end = start;
    while end < bytes.len() && bytes[end] != b'\n' {
        end += 1;
    }
    let line = &bytes[start..end];
    let mut index = 0usize;
    let mut negative = false;
    if line.first() == Some(&b'-') {
        negative = true;
        index = 1;
    }
    let mut value: i64 = 0;
    while let Some(byte) = line.get(index) {
        if !byte.is_ascii_digit() {
            break;
        }
        value = value
            .wrapping_mul(10)
            .wrapping_add(i64::from(byte.saturating_sub(b'0')));
        index += 1;
    }
    if negative {
        value = value.wrapping_neg();
    }
    vm.input_pos = end.saturating_add(1).min(bytes.len());
    value.cast_unsigned()
}

fn read_line(vm: &mut Vm<'_>) -> Result<u64, VmError> {
    let bytes = vm.input;
    let start = vm.input_pos.min(bytes.len());
    let mut end = start;
    while end < bytes.len() && bytes[end] != b'\n' {
        end += 1;
    }
    let mut line = &bytes[start..end];
    while line
        .last()
        .is_some_and(|byte| matches!(byte, b'\r' | b' ' | b'\t'))
    {
        line = &line[..line.len().saturating_sub(1)];
    }
    while line
        .first()
        .is_some_and(|byte| matches!(byte, b' ' | b'\t'))
    {
        line = &line[1..];
    }
    vm.input_pos = end.saturating_add(1).min(bytes.len());
    alloc_string(vm, line)
}

fn checksum32(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let Some(len) = non_negative_len(args, 1)? else {
        return Ok((-1_i64).cast_unsigned());
    };
    let bytes = vm.memory.read_bytes(arg(args, 0)?, len)?;
    let sum = bytes
        .iter()
        .fold(0_u32, |acc, byte| acc.wrapping_add(u32::from(*byte)));
    Ok(u64::from(sum))
}

fn alloc_string(vm: &mut Vm<'_>, bytes: &[u8]) -> Result<u64, VmError> {
    let address = vm.memory.alloc_bytes(bytes.len().saturating_add(1));
    vm.memory.write_bytes(address, bytes)?;
    let end = u64::try_from(bytes.len()).unwrap_or(0);
    vm.memory.write_bytes(address.saturating_add(end), &[0])?;
    Ok(address)
}

fn str_concat(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let mut bytes = vm.memory.c_string(arg(args, 0)?)?;
    let right = vm.memory.c_string(arg(args, 1)?)?;
    bytes.extend_from_slice(&right);
    alloc_string(vm, &bytes)
}

fn i64_to_string(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let text = arg(args, 0)?.cast_signed().to_string();
    alloc_string(vm, text.as_bytes())
}

fn atomic_add(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let address = arg(args, 0)?;
    let previous = vm.memory.load(address)?;
    let next = previous.wrapping_add(arg(args, 1)?);
    vm.memory.write_bytes(address, &next.to_le_bytes())?;
    Ok(previous)
}

fn atomic_cas(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let address = arg(args, 0)?;
    let expected = arg(args, 1)?;
    let previous = vm.memory.load(address)?;
    if previous == expected {
        vm.memory
            .write_bytes(address, &arg(args, 2)?.to_le_bytes())?;
    }
    Ok(previous)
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

fn mutex_lock(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let address = arg(args, 0)?;
    if address == 0 {
        return Err(VmError::new("mutex address is null"));
    }
    vm.memory.write_bytes(address, &1_u64.to_le_bytes())?;
    Ok(0)
}

fn futex_wait(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let address = arg(args, 0)?;
    if address == 0 {
        return Ok((-2_i64).cast_unsigned());
    }
    let expected = arg(args, 1)?;
    let timeout = arg(args, 2)?.cast_signed();
    let current = vm.memory.load(address)?;
    if current != expected {
        return Ok(1);
    }
    if timeout < 0 {
        return Err(VmError::new(
            "futex_wait with an infinite timeout cannot block in the single-threaded VM",
        ));
    }
    Ok((-1_i64).cast_unsigned())
}

fn futex_wake(args: &[u64]) -> Result<u64, VmError> {
    let address = arg(args, 0)?;
    let _count = arg(args, 1)?;
    if address == 0 {
        return Ok((-2_i64).cast_unsigned());
    }
    Ok(0)
}

fn mutex_unlock(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let address = arg(args, 0)?;
    if address == 0 {
        return Err(VmError::new("mutex address is null"));
    }
    vm.memory.write_bytes(address, &0_u64.to_le_bytes())?;
    Ok(0)
}
