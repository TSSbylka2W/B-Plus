use core::ffi::{c_char, c_void};

const O_RDONLY: i32 = 0;
const O_WRONLY: i32 = 1;
const O_CREAT: i32 = 64;
const O_TRUNC: i32 = 512;
const O_APPEND: i32 = 1024;
const SEEK_END: i32 = 2;
const SEEK_SET: i32 = 0;

unsafe extern "C" {
    fn write(fd: i32, buffer: *const c_void, count: usize) -> isize;
    fn read(fd: i32, buffer: *mut c_void, count: usize) -> isize;
    fn open(path: *const c_char, flags: i32, ...) -> i32;
    fn close(fd: i32) -> i32;
    fn lseek(fd: i32, offset: i64, whence: i32) -> i64;
    fn unlink(path: *const c_char) -> i32;
}

fn c_path(path: &[u8], buffer: &mut [u8; 1024]) -> Option<*const c_char> {
    if path.is_empty() || path.len() >= buffer.len() || path.contains(&0) {
        return None;
    }
    buffer[..path.len()].copy_from_slice(path);
    Some(buffer.as_ptr().cast::<c_char>())
}

fn empty_string() -> *mut u8 {
    super::arena::alloc(1, true)
}

fn raw_fd(fd: i64) -> Option<i32> {
    i32::try_from(fd).ok().filter(|value| *value >= 0)
}

fn open_fd(path: &[u8], mode: i64) -> Option<i32> {
    let flags = match mode {
        0 => O_RDONLY,
        1 => O_WRONLY | O_CREAT | O_TRUNC,
        2 => O_WRONLY | O_CREAT | O_APPEND,
        _ => return None,
    };
    let mut buffer = [0_u8; 1024];
    let name = c_path(path, &mut buffer)?;
    let fd = unsafe { open(name, flags, 0o644_i32) };
    (fd >= 0).then_some(fd)
}

fn write_all(fd: i32, mut data: &[u8]) -> i64 {
    let mut total = 0_i64;
    while !data.is_empty() {
        let written = unsafe { write(fd, data.as_ptr().cast::<c_void>(), data.len()) };
        if written <= 0 {
            return -1;
        }
        let Ok(done) = usize::try_from(written) else {
            return -1;
        };
        let Some(tail) = data.get(done..) else {
            return -1;
        };
        total = total.saturating_add(i64::try_from(done).unwrap_or(0));
        data = tail;
    }
    total
}

pub fn file_open(path: &[u8], mode: i64) -> i64 {
    open_fd(path, mode).map_or(-1, i64::from)
}

pub fn file_read(fd: i64, out: &mut [u8]) -> i64 {
    let Some(raw) = raw_fd(fd) else {
        return -1;
    };
    let count = unsafe { read(raw, out.as_mut_ptr().cast::<c_void>(), out.len()) };
    i64::try_from(count).unwrap_or(-1)
}

pub fn file_write(fd: i64, data: &[u8]) -> i64 {
    let Some(raw) = raw_fd(fd) else {
        return -1;
    };
    write_all(raw, data)
}

pub fn file_close(fd: i64) -> i64 {
    let Some(raw) = raw_fd(fd) else {
        return -1;
    };
    if unsafe { close(raw) } == 0 { 0 } else { -1 }
}

fn session_size(path: &[u8]) -> Option<i64> {
    let fd = open_fd(path, 0)?;
    let size = unsafe { lseek(fd, 0, SEEK_END) };
    unsafe {
        close(fd);
    }
    (size >= 0).then_some(size)
}

pub fn file_size(path: &[u8]) -> i64 {
    session_size(path).unwrap_or(-1)
}

pub fn file_exists(path: &[u8]) -> bool {
    let Some(fd) = open_fd(path, 0) else {
        return false;
    };
    unsafe {
        close(fd);
    }
    true
}

pub fn file_remove(path: &[u8]) -> i64 {
    let mut buffer = [0_u8; 1024];
    let Some(name) = c_path(path, &mut buffer) else {
        return -1;
    };
    if unsafe { unlink(name) } == 0 { 0 } else { -1 }
}

pub fn read_file(path: &[u8]) -> *mut u8 {
    let Some(fd) = open_fd(path, 0) else {
        return empty_string();
    };
    let size = unsafe { lseek(fd, 0, SEEK_END) };
    if size < 0 {
        unsafe {
            close(fd);
        }
        return empty_string();
    }
    unsafe {
        lseek(fd, 0, SEEK_SET);
    }
    let Ok(capacity) = usize::try_from(size) else {
        unsafe {
            close(fd);
        }
        return empty_string();
    };
    let Some(bytes) = capacity.checked_add(1) else {
        unsafe {
            close(fd);
        }
        return empty_string();
    };
    let buffer = super::arena::alloc(bytes, true);
    if buffer.is_null() {
        unsafe {
            close(fd);
        }
        return empty_string();
    }
    let mut total = 0_usize;
    while total < capacity {
        let count = unsafe { read(fd, buffer.add(total).cast::<c_void>(), capacity - total) };
        if count <= 0 {
            break;
        }
        let Ok(done) = usize::try_from(count) else {
            break;
        };
        total += done;
    }
    unsafe {
        buffer.add(total).write(0);
        close(fd);
    }
    buffer
}

pub fn write_file(path: &[u8], data: &[u8]) -> i64 {
    let Some(fd) = open_fd(path, 1) else {
        return -1;
    };
    let total = write_all(fd, data);
    unsafe {
        close(fd);
    }
    total
}
