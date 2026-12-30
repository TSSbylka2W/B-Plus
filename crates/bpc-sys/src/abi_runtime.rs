use crate::abi_common::{bytes, bytes_mut, c_strlen};
use crate::platform;

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_console_write(pointer: *const u8, len: usize) {
    if let Some(data) = bytes(pointer, len) {
        platform::console_write(data);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_print_i64(value: i64) -> i64 {
    platform::print_i64(value);
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_print_str(pointer: *const u8) -> i64 {
    let len = c_strlen(pointer);
    if let Some(data) = bytes(pointer, len) {
        platform::console_write(data);
        if !matches!(data.last(), Some(b'\n')) {
            platform::console_write(b"\n");
        }
    } else {
        platform::console_write(b"\n");
    }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_print_bool(value: i64) -> i64 {
    if value != 0 {
        platform::console_write(b"true\n");
    } else {
        platform::console_write(b"false\n");
    }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_strlen(pointer: *const u8) -> i64 {
    i64::try_from(c_strlen(pointer)).unwrap_or(i64::MAX)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_strcmp(left: *const u8, right: *const u8) -> i32 {
    if left.is_null() || right.is_null() {
        return -i32::from(left.is_null() != right.is_null());
    }
    let mut index = 0_usize;
    loop {
        let first = unsafe { left.add(index).read() };
        let second = unsafe { right.add(index).read() };
        if first != second || first == 0 {
            return match first.cmp(&second) {
                core::cmp::Ordering::Less => -1,
                core::cmp::Ordering::Greater => 1,
                core::cmp::Ordering::Equal => 0,
            };
        }
        index += 1;
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_memcmp(left: *const u8, right: *const u8, len: i64) -> i32 {
    let Ok(len) = usize::try_from(len) else {
        return -1;
    };
    if len == 0 {
        return 0;
    }
    if left.is_null() || right.is_null() {
        return -1;
    }
    let first = unsafe { core::slice::from_raw_parts(left, len) };
    let second = unsafe { core::slice::from_raw_parts(right, len) };
    for (a, b) in first.iter().zip(second.iter()) {
        if a != b {
            return if a < b { -1 } else { 1 };
        }
    }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_getchar() -> i32 {
    platform::read_byte()
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_exit(code: i32) -> ! {
    platform::exit(code)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_abort() -> ! {
    platform::exit(3)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_monotonic_ms() -> i64 {
    platform::monotonic_ms()
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_trim_working_set() {
    platform::trim_working_set();
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_csprng_fill(buffer: *mut u8, len: i64) -> i64 {
    let Ok(len) = usize::try_from(len) else {
        return -1;
    };
    let Some(out) = bytes_mut(buffer, len) else {
        return -1;
    };
    if crate::random::fill_random(out).is_ok() {
        0
    } else {
        -1
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_str_find_byte(text: *const u8, byte_val: i64, start: i64) -> i64 {
    let needle = byte_val.cast_unsigned() & 0xff;
    if text.is_null() || needle == 0 || start < 0 {
        return -1;
    }
    let needle = u8::try_from(needle).unwrap_or(0);
    let Ok(start) = usize::try_from(start) else {
        return -1;
    };
    let mut index = 0_usize;
    let mut pointer = text;
    while index < start || (pointer as usize) & 15 != 0 {
        let byte = unsafe { *pointer };
        if byte == 0 {
            return -1;
        }
        if index >= start && byte == needle {
            return i64::try_from(index).unwrap_or(-1);
        }
        index += 1;
        pointer = unsafe { pointer.add(1) };
    }
    scan_byte_blocks(pointer, needle, index)
}

#[cfg(target_arch = "x86_64")]
fn scan_byte_blocks(pointer: *const u8, needle: u8, mut index: usize) -> i64 {
    use core::arch::x86_64::{
        __m128i, _mm_cmpeq_epi8, _mm_movemask_epi8, _mm_set1_epi8, _mm_setzero_si128,
    };
    let pattern = unsafe { _mm_set1_epi8(needle.cast_signed()) };
    let zero = unsafe { _mm_setzero_si128() };
    let mut pointer = pointer;
    loop {
        let raw = unsafe { core::ptr::read_unaligned(pointer.cast::<[u8; 16]>()) };
        let chunk = unsafe { core::mem::transmute::<[u8; 16], __m128i>(raw) };
        let matches = unsafe { _mm_movemask_epi8(_mm_cmpeq_epi8(chunk, pattern)) }.cast_unsigned();
        let zeroes = unsafe { _mm_movemask_epi8(_mm_cmpeq_epi8(chunk, zero)) }.cast_unsigned();
        let union = matches | zeroes;
        if union != 0 {
            let lane = union.trailing_zeros();
            let position = index + usize::try_from(lane).unwrap_or(0);
            if matches & (1_u32 << lane) == 0 {
                return -1;
            }
            return i64::try_from(position).unwrap_or(-1);
        }
        index += 16;
        pointer = unsafe { pointer.add(16) };
    }
}

#[cfg(not(target_arch = "x86_64"))]
fn scan_byte_blocks(mut pointer: *const u8, needle: u8, mut index: usize) -> i64 {
    loop {
        let byte = unsafe { *pointer };
        if byte == 0 {
            return -1;
        }
        if byte == needle {
            return i64::try_from(index).unwrap_or(-1);
        }
        index += 1;
        pointer = unsafe { pointer.add(1) };
    }
}
