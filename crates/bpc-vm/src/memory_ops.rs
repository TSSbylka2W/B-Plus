use crate::error::VmError;
use crate::exec::Vm;
use crate::stdlib::arg;

pub fn mem_alloc(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let size = arg(args, 0)?.cast_signed();
    if size <= 0 {
        return Ok(0);
    }
    let Ok(count) = usize::try_from(size) else {
        return Ok(0);
    };
    Ok(vm.memory.alloc_bytes(count))
}

pub fn mem_mark_secret(_args: &[u64]) -> u64 {
    0
}

pub fn mem_const_eq(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let Some(count) = non_negative_len(args, 2)? else {
        return Ok(0);
    };
    let left = vm.memory.read_bytes(arg(args, 0)?, count)?;
    let right = vm.memory.read_bytes(arg(args, 1)?, count)?;
    let mut difference = 0_u8;
    for index in 0..count {
        difference |=
            left.get(index).copied().unwrap_or(0) ^ right.get(index).copied().unwrap_or(0);
    }
    Ok(u64::from(difference == 0))
}

pub fn mem_free_secret(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let address = arg(args, 0)?;
    let Some(count) = non_negative_len(args, 1)? else {
        return Ok((-1_i64).cast_unsigned());
    };
    vm.memory.zero_bytes(address, count)?;
    Ok(0)
}

pub fn non_negative_len(args: &[u64], index: usize) -> Result<Option<usize>, VmError> {
    let len = arg(args, index)?.cast_signed();
    if len < 0 {
        return Ok(None);
    }
    Ok(usize::try_from(len).ok())
}

pub fn mem_copy(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let dest = arg(args, 0)?;
    let source = arg(args, 1)?;
    let Some(count) = non_negative_len(args, 2)? else {
        return Ok((-1_i64).cast_unsigned());
    };
    vm.memory.copy_bytes(dest, source, count)?;
    arg(args, 2)
}

pub fn mem_set(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let dest = arg(args, 0)?;
    let value = arg(args, 1)?;
    let Some(count) = non_negative_len(args, 2)? else {
        return Ok((-1_i64).cast_unsigned());
    };
    let fill = vec![u8::try_from(value & 0xFF).unwrap_or(0); count];
    vm.memory.write_bytes(dest, &fill)?;
    arg(args, 2)
}

fn mem_offset(args: &[u64], index: usize) -> Result<Option<u64>, VmError> {
    let offset = arg(args, index)?.cast_signed();
    if offset < 0 {
        return Ok(None);
    }
    Ok(Some(offset.cast_unsigned()))
}

pub fn mem_read_u8(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let Some(offset) = mem_offset(args, 1)? else {
        return Ok((-1_i64).cast_unsigned());
    };
    let address = arg(args, 0)?.saturating_add(offset);
    let bytes = vm.memory.read_bytes(address, 1)?;
    Ok(u64::from(bytes.first().copied().unwrap_or(0)))
}

pub fn mem_write_u8(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let Some(offset) = mem_offset(args, 1)? else {
        return Ok((-1_i64).cast_unsigned());
    };
    let address = arg(args, 0)?.saturating_add(offset);
    let byte = u8::try_from(arg(args, 2)? & 0xFF).unwrap_or(0);
    vm.memory.write_bytes(address, &[byte])?;
    Ok(0)
}

pub fn mem_read_i64(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let Some(offset) = mem_offset(args, 1)? else {
        return Ok((-1_i64).cast_unsigned());
    };
    let address = arg(args, 0)?.saturating_add(offset);
    vm.memory.load(address)
}

pub fn mem_write_i64(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let Some(offset) = mem_offset(args, 1)? else {
        return Ok((-1_i64).cast_unsigned());
    };
    let address = arg(args, 0)?.saturating_add(offset);
    let value = arg(args, 2)?;
    vm.memory.write_bytes(address, &value.to_le_bytes())?;
    Ok(0)
}
