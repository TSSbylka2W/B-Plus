use crate::error::VmError;
use crate::exec::Vm;
use crate::stdlib::arg;

pub fn read_i64(vm: &mut Vm<'_>) -> u64 {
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

pub fn read_line(vm: &mut Vm<'_>) -> Result<u64, VmError> {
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

pub fn checksum32(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let Some(len) = crate::memory_ops::non_negative_len(args, 1)? else {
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

pub fn str_concat(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let mut bytes = vm.memory.c_string(arg(args, 0)?)?;
    let right = vm.memory.c_string(arg(args, 1)?)?;
    bytes.extend_from_slice(&right);
    alloc_string(vm, &bytes)
}

pub fn i64_to_string(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let text = arg(args, 0)?.cast_signed().to_string();
    alloc_string(vm, text.as_bytes())
}

pub fn atomic_add(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let address = arg(args, 0)?;
    let previous = vm.memory.load(address)?;
    let next = previous.wrapping_add(arg(args, 1)?);
    vm.memory.write_bytes(address, &next.to_le_bytes())?;
    Ok(previous)
}

pub fn atomic_cas(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let address = arg(args, 0)?;
    let expected = arg(args, 1)?;
    let previous = vm.memory.load(address)?;
    if previous == expected {
        vm.memory
            .write_bytes(address, &arg(args, 2)?.to_le_bytes())?;
    }
    Ok(previous)
}

pub fn mutex_lock(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let address = arg(args, 0)?;
    if address == 0 {
        return Err(VmError::new("mutex address is null"));
    }
    vm.memory.write_bytes(address, &1_u64.to_le_bytes())?;
    Ok(0)
}

pub fn futex_wait(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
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

pub fn futex_wake(args: &[u64]) -> Result<u64, VmError> {
    let address = arg(args, 0)?;
    let _count = arg(args, 1)?;
    if address == 0 {
        return Ok((-2_i64).cast_unsigned());
    }
    Ok(0)
}

pub fn mutex_unlock(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let address = arg(args, 0)?;
    if address == 0 {
        return Err(VmError::new("mutex address is null"));
    }
    vm.memory.write_bytes(address, &0_u64.to_le_bytes())?;
    Ok(0)
}
