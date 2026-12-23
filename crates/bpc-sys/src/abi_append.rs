use crate::abi_common::bytes;
use crate::platform;

pub fn append_file(path: &[u8], data: &[u8]) -> i32 {
    platform::append_bytes(path, data)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_rt_append_file(
    path_ptr: *const u8,
    path_len: usize,
    data_ptr: *const u8,
    data_len: usize,
) -> i32 {
    let Some(path) = bytes(path_ptr, path_len) else {
        return -1;
    };
    let Some(data) = bytes(data_ptr, data_len) else {
        return -1;
    };
    append_file(path, data)
}
