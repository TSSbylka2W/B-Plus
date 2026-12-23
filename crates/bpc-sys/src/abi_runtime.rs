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
