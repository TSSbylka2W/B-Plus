use crate::abi_common::{bytes, bytes_mut, c_strlen};
use crate::platform;

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_file_open(path: *const u8, mode: i64) -> i64 {
    let Some(name) = bytes(path, c_strlen(path)) else {
        return -1;
    };
    platform::file_open(name, mode)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_file_read(fd: i64, buffer: *mut u8, len: i64) -> i64 {
    let Ok(len) = usize::try_from(len) else {
        return -1;
    };
    let Some(out) = bytes_mut(buffer, len) else {
        return -1;
    };
    platform::file_read(fd, out)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_file_write(fd: i64, buffer: *const u8, len: i64) -> i64 {
    let Ok(len) = usize::try_from(len) else {
        return -1;
    };
    let Some(data) = bytes(buffer, len) else {
        return -1;
    };
    platform::file_write(fd, data)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_file_close(fd: i64) -> i64 {
    platform::file_close(fd)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_file_size(path: *const u8) -> i64 {
    let Some(name) = bytes(path, c_strlen(path)) else {
        return -1;
    };
    platform::file_size(name)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_file_exists(path: *const u8) -> i64 {
    let Some(name) = bytes(path, c_strlen(path)) else {
        return 0;
    };
    i64::from(platform::file_exists(name))
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_file_remove(path: *const u8) -> i64 {
    let Some(name) = bytes(path, c_strlen(path)) else {
        return -1;
    };
    platform::file_remove(name)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_read_file(path: *const u8) -> *mut u8 {
    let Some(name) = bytes(path, c_strlen(path)) else {
        return platform::alloc(1, true);
    };
    platform::read_file(name)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_file_list(path: *const u8) -> *mut u8 {
    let Some(name) = bytes(path, c_strlen(path)) else {
        return platform::alloc(1, true);
    };
    platform::file_list(name)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_file_make_dir(path: *const u8) -> i64 {
    let Some(name) = bytes(path, c_strlen(path)) else {
        return -1;
    };
    platform::file_make_dir(name)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_write_file(path: *const u8, data: *const u8) -> i64 {
    let Some(name) = bytes(path, c_strlen(path)) else {
        return -1;
    };
    let Some(contents) = bytes(data, c_strlen(data)) else {
        return -1;
    };
    platform::write_file(name, contents)
}
