use core::ffi::{c_char, c_void};
use core::ptr;

const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const MAP_PRIVATE: i32 = 2;
const MAP_ANONYMOUS: i32 = 0x20;
const O_RDONLY: i32 = 0;
const O_WRONLY: i32 = 1;
const O_CREAT: i32 = 64;
const O_APPEND: i32 = 1024;
const SEEK_END: i32 = 2;
const SEEK_SET: i32 = 0;
const CLOCK_MONOTONIC: i32 = 1;

unsafe extern "C" {
    fn write(fd: i32, buffer: *const c_void, count: usize) -> isize;
    fn read(fd: i32, buffer: *mut c_void, count: usize) -> isize;
    fn open(path: *const c_char, flags: i32, ...) -> i32;
    fn close(fd: i32) -> i32;
    fn lseek(fd: i32, offset: i64, whence: i32) -> i64;
    fn mmap(
        address: *mut c_void,
        length: usize,
        protection: i32,
        flags: i32,
        fd: i32,
        offset: i64,
    ) -> *mut c_void;
    fn munmap(address: *mut c_void, length: usize) -> i32;
    fn _exit(code: i32) -> !;
    fn clock_gettime(clock: i32, time: *mut [i64; 2]) -> i32;
}

fn c_path(path: &[u8], buffer: &mut [u8; 1024]) -> Option<*const c_char> {
    if path.is_empty() || path.len() >= buffer.len() || path.contains(&0) {
        return None;
    }
    buffer[..path.len()].copy_from_slice(path);
    Some(buffer.as_ptr().cast::<c_char>())
}

pub fn append_bytes(path: &[u8], data: &[u8]) -> i32 {
    let mut buffer = [0_u8; 1024];
    let Some(name) = c_path(path, &mut buffer) else {
        return -1;
    };
    let fd = unsafe { open(name, O_WRONLY | O_CREAT | O_APPEND, 0o644_i32) };
    if fd < 0 {
        return -1;
    }
    let mut rest = data;
    while !rest.is_empty() {
        let written = unsafe { write(fd, rest.as_ptr().cast::<c_void>(), rest.len()) };
        if written <= 0 {
            unsafe {
                close(fd);
            }
            return -1;
        }
        let Ok(done) = usize::try_from(written) else {
            unsafe {
                close(fd);
            }
            return -1;
        };
        let Some(tail) = rest.get(done..) else {
            unsafe {
                close(fd);
            }
            return -1;
        };
        rest = tail;
    }
    unsafe {
        close(fd);
    }
    i32::try_from(data.len()).unwrap_or(-1)
}

pub fn mmap_open(path: &[u8]) -> Option<(*mut u8, usize)> {
    let mut buffer = [0_u8; 1024];
    let name = c_path(path, &mut buffer)?;
    let fd = unsafe { open(name, O_RDONLY) };
    if fd < 0 {
        return None;
    }
    let length = unsafe { lseek(fd, 0, SEEK_END) };
    unsafe {
        lseek(fd, 0, SEEK_SET);
    }
    let Ok(len) = usize::try_from(length) else {
        unsafe {
            close(fd);
        }
        return None;
    };
    if len == 0 {
        unsafe {
            close(fd);
        }
        return None;
    }
    let mapped = unsafe { mmap(ptr::null_mut(), len, PROT_READ, MAP_PRIVATE, fd, 0) };
    unsafe {
        close(fd);
    }
    if mapped.addr() == usize::MAX || mapped.is_null() {
        return None;
    }
    Some((mapped.cast::<u8>(), len))
}

pub fn mmap_close(pointer: *mut u8, len: usize) {
    if pointer.is_null() || len == 0 {
        return;
    }
    unsafe {
        munmap(pointer.cast::<c_void>(), len);
    }
}

pub fn console_write(data: &[u8]) {
    let mut rest = data;
    while !rest.is_empty() {
        let written = unsafe { write(1, rest.as_ptr().cast::<c_void>(), rest.len()) };
        if written <= 0 {
            return;
        }
        let Ok(done) = usize::try_from(written) else {
            return;
        };
        let Some(tail) = rest.get(done..) else {
            return;
        };
        rest = tail;
    }
}

pub fn print_i64(value: i64) {
    let mut buffer = [0_u8; 24];
    let mut cursor = buffer.len() - 1;
    buffer[cursor] = b'\n';
    let negative = value < 0;
    let mut magnitude = value.unsigned_abs();
    loop {
        cursor -= 1;
        let digit = u8::try_from(magnitude % 10).unwrap_or(0);
        buffer[cursor] = b'0' + digit;
        magnitude /= 10;
        if magnitude == 0 {
            break;
        }
    }
    if negative {
        cursor -= 1;
        buffer[cursor] = b'-';
    }
    console_write(&buffer[cursor..]);
}

pub fn read_byte() -> i32 {
    let mut byte = 0_u8;
    let count = unsafe { read(0, (&raw mut byte).cast::<c_void>(), 1) };
    if count == 1 { i32::from(byte) } else { -1 }
}

pub(super) fn reserve_pages(bytes: usize) -> *mut u8 {
    let mapped = unsafe {
        mmap(
            ptr::null_mut(),
            bytes,
            PROT_READ | PROT_WRITE,
            MAP_PRIVATE | MAP_ANONYMOUS,
            -1,
            0,
        )
    };
    if mapped.is_null() || mapped.addr() == usize::MAX {
        ptr::null_mut()
    } else {
        mapped.cast::<u8>()
    }
}

pub(super) fn release_pages(pointer: *mut u8, bytes: usize) {
    unsafe {
        munmap(pointer.cast::<c_void>(), bytes);
    }
}

pub use super::arena::{alloc, free};

pub fn exit(code: i32) -> ! {
    unsafe { _exit(code) }
}

pub fn monotonic_ms() -> i64 {
    let mut time = [0_i64; 2];
    let rc = unsafe { clock_gettime(CLOCK_MONOTONIC, &raw mut time) };
    if rc != 0 {
        return 0;
    }
    time[0]
        .saturating_mul(1000)
        .saturating_add(time[1] / 1_000_000)
}

pub fn trim_working_set() {}
