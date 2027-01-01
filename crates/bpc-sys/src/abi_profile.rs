use crate::abi_common::bytes;
use std::fs;
use std::path::Path;

const PROFILE_MAGIC: &[u8; 4] = b"BPP1";

pub fn write_profile(path: &[u8], meta: &[u8], counts: &[u8]) -> i32 {
    if !counts.len().is_multiple_of(8) {
        return -1;
    }
    let Ok(meta_len) = u32::try_from(meta.len()) else {
        return -1;
    };
    let Ok(count) = u32::try_from(counts.len() / 8) else {
        return -1;
    };
    let Ok(text) = std::str::from_utf8(path) else {
        return -1;
    };
    let target = Path::new(text);
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
        && fs::create_dir_all(parent).is_err()
    {
        return -1;
    }
    let mut buffer = Vec::with_capacity(
        12_usize
            .saturating_add(meta.len())
            .saturating_add(counts.len()),
    );
    buffer.extend_from_slice(PROFILE_MAGIC);
    buffer.extend_from_slice(&meta_len.to_le_bytes());
    buffer.extend_from_slice(&count.to_le_bytes());
    buffer.extend_from_slice(meta);
    buffer.extend_from_slice(counts);
    match fs::write(target, buffer) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_rt_profile_write(
    path_ptr: *const u8,
    path_len: usize,
    meta_ptr: *const u8,
    meta_len: usize,
    counts_ptr: *const u8,
    counts_len: usize,
) -> i32 {
    let Some(path) = bytes(path_ptr, path_len) else {
        return -1;
    };
    let Some(meta) = bytes(meta_ptr, meta_len) else {
        return -1;
    };
    let Some(counts) = bytes(counts_ptr, counts_len) else {
        return -1;
    };
    write_profile(path, meta, counts)
}
