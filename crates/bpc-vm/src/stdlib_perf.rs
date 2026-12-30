use crate::error::VmError;
use crate::exec::Vm;
use crate::memory_ops::non_negative_len;
use crate::stdlib::arg;

pub fn monotonic_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

pub fn csprng_fill(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let address = arg(args, 0)?;
    let Some(count) = non_negative_len(args, 1)? else {
        return Ok((-1_i64).cast_unsigned());
    };
    if count > 1024 * 1024 {
        return Ok((-1_i64).cast_unsigned());
    }
    super::services::fill_random(vm, address, count)
}

pub fn find_header_end(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let Some(len) = non_negative_len(args, 1)? else {
        return Ok((-1_i64).cast_unsigned());
    };
    let bytes = vm.memory.read_bytes(arg(args, 0)?, len)?;
    let found = bytes
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map_or((-1_i64).cast_unsigned(), |index| {
            u64::try_from(index).unwrap_or(u64::MAX)
        });
    Ok(found)
}

pub fn taint_slice_checked(args: &[u64]) -> u64 {
    let offset = arg(args, 1).unwrap_or(u64::MAX).cast_signed();
    let len = arg(args, 2).unwrap_or(u64::MAX).cast_signed();
    let recv_len = arg(args, 3).unwrap_or(u64::MAX).cast_signed();
    let valid = offset >= 0
        && len >= 0
        && recv_len >= 0
        && offset.checked_add(len).is_some_and(|end| end <= recv_len);
    if valid { 0 } else { (-1_i64).cast_unsigned() }
}

pub fn find_str_byte(vm: &Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let text = arg(args, 0)?;
    let needle = u8::try_from(arg(args, 1)? & 0xff).unwrap_or(0);
    let start = arg(args, 2)?.cast_signed();
    if needle == 0 || start < 0 {
        return Ok((-1_i64).cast_unsigned());
    }
    let Ok(start) = usize::try_from(start) else {
        return Ok((-1_i64).cast_unsigned());
    };
    let bytes = vm.memory.c_string(text)?;
    let found = bytes
        .get(start..)
        .and_then(|tail| tail.iter().position(|byte| *byte == needle))
        .and_then(|offset| start.checked_add(offset))
        .map_or((-1_i64).cast_unsigned(), |index| {
            u64::try_from(index).unwrap_or(u64::MAX)
        });
    Ok(found)
}

pub fn find_pattern(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let Some(len) = non_negative_len(args, 1)? else {
        return Ok((-1_i64).cast_unsigned());
    };
    let Some(pat_len) = non_negative_len(args, 3)? else {
        return Ok((-1_i64).cast_unsigned());
    };
    if pat_len == 0 || pat_len > len {
        return Ok((-1_i64).cast_unsigned());
    }
    let haystack = vm.memory.read_bytes(arg(args, 0)?, len)?;
    let needle = vm.memory.read_bytes(arg(args, 2)?, pat_len)?;
    let found = haystack
        .windows(pat_len)
        .position(|window| window == needle.as_slice())
        .map_or((-1_i64).cast_unsigned(), |index| {
            u64::try_from(index).unwrap_or(u64::MAX)
        });
    Ok(found)
}
