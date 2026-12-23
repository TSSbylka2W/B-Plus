use super::win_api::{wide, write_all};
use super::win_decl::{
    CREATE_ALWAYS, CloseHandle, CreateFileW, DeleteFileW, FILE_APPEND_DATA, FILE_ATTRIBUTE_NORMAL,
    FILE_SHARE_READ_WRITE, GENERIC_READ, GENERIC_WRITE, GetFileSizeEx, Handle, INVALID_HANDLE_VALUE,
    OPEN_ALWAYS, OPEN_EXISTING, ReadFile, WriteFile,
};
use core::ffi::c_void;
use core::ptr;

fn handle_of(fd: i64) -> Option<Handle> {
    let raw = usize::try_from(fd).ok()?;
    if raw == 0 || raw == INVALID_HANDLE_VALUE {
        return None;
    }
    Some(ptr::without_provenance_mut::<c_void>(raw))
}

fn empty_string() -> *mut u8 {
    super::arena::alloc(1, true)
}

fn open_handle(path: &[u8], access: u32, disposition: u32) -> Option<Handle> {
    let name = wide(path)?;
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            access,
            FILE_SHARE_READ_WRITE,
            ptr::null_mut(),
            disposition,
            FILE_ATTRIBUTE_NORMAL,
            ptr::null_mut(),
        )
    };
    if handle.is_null() || handle.addr() == INVALID_HANDLE_VALUE {
        None
    } else {
        Some(handle)
    }
}

pub fn file_open(path: &[u8], mode: i64) -> i64 {
    let (access, disposition) = match mode {
        0 => (GENERIC_READ, OPEN_EXISTING),
        1 => (GENERIC_WRITE, CREATE_ALWAYS),
        2 => (FILE_APPEND_DATA, OPEN_ALWAYS),
        _ => return -1,
    };
    let Some(handle) = open_handle(path, access, disposition) else {
        return -1;
    };
    i64::try_from(handle.addr()).unwrap_or(-1)
}

pub fn file_read(fd: i64, out: &mut [u8]) -> i64 {
    let Some(handle) = handle_of(fd) else {
        return -1;
    };
    let length = u32::try_from(out.len()).unwrap_or(u32::MAX);
    let mut read = 0_u32;
    let ok = unsafe {
        ReadFile(
            handle,
            out.as_mut_ptr(),
            length,
            &raw mut read,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        -1
    } else {
        i64::from(read)
    }
}

pub fn file_write(fd: i64, data: &[u8]) -> i64 {
    let Some(handle) = handle_of(fd) else {
        return -1;
    };
    let mut rest = data;
    let mut total = 0_i64;
    while !rest.is_empty() {
        let chunk = u32::try_from(rest.len()).unwrap_or(u32::MAX);
        let mut written = 0_u32;
        let ok = unsafe {
            WriteFile(
                handle,
                rest.as_ptr(),
                chunk,
                &raw mut written,
                ptr::null_mut(),
            )
        };
        let done = usize::try_from(written).unwrap_or(0);
        let Some(tail) = rest.get(done..) else {
            return -1;
        };
        if ok == 0 || done == 0 {
            return -1;
        }
        total = total.saturating_add(i64::try_from(done).unwrap_or(0));
        rest = tail;
    }
    total
}

pub fn file_close(fd: i64) -> i64 {
    let Some(handle) = handle_of(fd) else {
        return -1;
    };
    if unsafe { CloseHandle(handle.addr()) } != 0 {
        0
    } else {
        -1
    }
}

pub fn file_size(path: &[u8]) -> i64 {
    let Some(handle) = open_handle(path, GENERIC_READ, OPEN_EXISTING) else {
        return -1;
    };
    let mut size = 0_i64;
    let ok = unsafe { GetFileSizeEx(handle, &raw mut size) };
    unsafe {
        CloseHandle(handle.addr());
    }
    if ok != 0 && size >= 0 { size } else { -1 }
}

pub fn file_exists(path: &[u8]) -> bool {
    let Some(handle) = open_handle(path, GENERIC_READ, OPEN_EXISTING) else {
        return false;
    };
    unsafe {
        CloseHandle(handle.addr());
    }
    true
}

pub fn file_remove(path: &[u8]) -> i64 {
    let Some(name) = wide(path) else {
        return -1;
    };
    if unsafe { DeleteFileW(name.as_ptr()) } != 0 {
        0
    } else {
        -1
    }
}

pub fn read_file(path: &[u8]) -> *mut u8 {
    let Some(handle) = open_handle(path, GENERIC_READ, OPEN_EXISTING) else {
        return empty_string();
    };
    let mut size = 0_i64;
    let sized = unsafe { GetFileSizeEx(handle, &raw mut size) };
    let Some(capacity) = usize::try_from(size).ok().filter(|value| *value > 0) else {
        if sized == 0 && size == 0 {
            unsafe {
                CloseHandle(handle.addr());
            }
            return empty_string();
        }
        let empty = empty_string();
        unsafe {
            CloseHandle(handle.addr());
        }
        return empty;
    };
    let Some(bytes) = capacity.checked_add(1) else {
        unsafe {
            CloseHandle(handle.addr());
        }
        return empty_string();
    };
    let buffer = super::arena::alloc(bytes, true);
    if buffer.is_null() {
        unsafe {
            CloseHandle(handle.addr());
        }
        return empty_string();
    }
    let mut total = 0_usize;
    while total < capacity {
        let chunk = u32::try_from(capacity - total).unwrap_or(u32::MAX);
        let mut read = 0_u32;
        let ok = unsafe {
            ReadFile(
                handle,
                buffer.add(total),
                chunk,
                &raw mut read,
                ptr::null_mut(),
            )
        };
        let done = usize::try_from(read).unwrap_or(0);
        if ok == 0 || done == 0 {
            break;
        }
        total += done;
    }
    unsafe {
        buffer.add(total).write(0);
        CloseHandle(handle.addr());
    }
    buffer
}

pub fn write_file(path: &[u8], data: &[u8]) -> i64 {
    let Some(handle) = open_handle(path, GENERIC_WRITE, CREATE_ALWAYS) else {
        return -1;
    };
    let ok = write_all(handle, data);
    unsafe {
        CloseHandle(handle.addr());
    }
    if ok {
        i64::try_from(data.len()).unwrap_or(-1)
    } else {
        -1
    }
}
