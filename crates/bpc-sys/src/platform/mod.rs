mod arena;
#[cfg(windows)]
mod win_api;
#[cfg(windows)]
mod win_bsp;
#[cfg(windows)]
mod win_decl;
#[cfg(windows)]
mod win_file;
#[cfg(windows)]
pub use win_api::*;
#[cfg(windows)]
pub use win_bsp::bsp_run;
#[cfg(windows)]
pub use win_decl::Handle;
#[cfg(windows)]
pub use win_file::{
    file_close, file_exists, file_open, file_read, file_remove, file_size, file_write, read_file,
    write_file,
};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
mod unix_bsp;
#[cfg(unix)]
mod unix_file;
#[cfg(unix)]
pub use unix::*;
#[cfg(unix)]
pub use unix_bsp::bsp_run;
#[cfg(unix)]
pub use unix_file::{
    file_close, file_exists, file_open, file_read, file_remove, file_size, file_write, read_file,
    write_file,
};

fn empty_string() -> *mut u8 {
    arena::alloc(1, true)
}

fn join_names(mut names: Vec<Vec<u8>>) -> *mut u8 {
    names.sort_unstable();
    if names.is_empty() {
        return empty_string();
    }
    let mut size = 0_usize;
    for name in &names {
        let Some(next) = size
            .checked_add(name.len())
            .and_then(|value| value.checked_add(1))
        else {
            return empty_string();
        };
        size = next;
    }
    let buffer = arena::alloc(size, true);
    if buffer.is_null() {
        return empty_string();
    }
    let mut offset = 0_usize;
    for (index, name) in names.iter().enumerate() {
        if index > 0 {
            // SAFETY: `offset` stays below `size` because every name and separator was counted.
            unsafe {
                core::ptr::write(buffer.add(offset), b'\n');
            }
            offset = offset.saturating_add(1);
        }
        // SAFETY: `offset + name.len()` stays within the allocated `size` bytes.
        unsafe {
            core::ptr::copy_nonoverlapping(name.as_ptr(), buffer.add(offset), name.len());
        }
        offset = offset.saturating_add(name.len());
    }
    // SAFETY: `offset` equals `size - 1`, so the final NUL fits in the allocation.
    unsafe {
        core::ptr::write(buffer.add(offset), 0);
    }
    buffer
}

pub fn file_list(path: &[u8]) -> *mut u8 {
    let text = String::from_utf8_lossy(path);
    let Ok(entries) = std::fs::read_dir(text.as_ref()) else {
        return empty_string();
    };
    let mut names = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_file() {
            names.push(
                entry
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
                    .into_bytes(),
            );
        }
    }
    join_names(names)
}

pub fn file_make_dir(path: &[u8]) -> i64 {
    if path.is_empty() {
        return -1;
    }
    let text = String::from_utf8_lossy(path);
    match std::fs::create_dir_all(text.as_ref()) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}
