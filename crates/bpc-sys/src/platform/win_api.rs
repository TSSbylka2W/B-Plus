use super::win_decl::{
    CP_UTF8, CloseHandle, CreateFileMappingW, CreateFileW, CreateThread, ExitProcess,
    FILE_APPEND_DATA, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_SEQUENTIAL_SCAN, FILE_MAP_READ,
    FILE_SHARE_READ_WRITE, GENERIC_READ, GetCurrentProcess, GetFileSizeEx, GetStdHandle,
    GetTickCount64, Handle, INVALID_HANDLE_VALUE, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE,
    MapViewOfFile, MultiByteToWideChar, OPEN_ALWAYS, OPEN_EXISTING, PAGE_READONLY, PAGE_READWRITE,
    ReadFile, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetProcessWorkingSetSize, UnmapViewOfFile,
    VirtualAlloc, VirtualFree, WaitForSingleObject, WaitOnAddress, WakeByAddressAll, WriteFile,
};
use core::ffi::c_void;
use core::ptr;

pub(super) fn wide(path: &[u8]) -> Option<[u16; 1024]> {
    let source_len = i32::try_from(path.len()).ok()?;
    let mut buffer = [0_u16; 1024];
    let written = {
        unsafe {
            MultiByteToWideChar(
                CP_UTF8,
                0,
                path.as_ptr(),
                source_len,
                buffer.as_mut_ptr(),
                1023,
            )
        }
    };
    if written <= 0 || path.is_empty() {
        return None;
    }
    Some(buffer)
}

pub fn append_bytes(path: &[u8], data: &[u8]) -> i32 {
    let Some(name) = wide(path) else {
        return -1;
    };
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            FILE_APPEND_DATA,
            FILE_SHARE_READ_WRITE,
            ptr::null_mut(),
            OPEN_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            ptr::null_mut(),
        )
    };
    if handle.is_null() || handle.addr() == INVALID_HANDLE_VALUE {
        return -1;
    }
    let ok = write_all(handle, data);
    unsafe {
        CloseHandle(handle.addr());
    }
    if ok {
        i32::try_from(data.len()).unwrap_or(-1)
    } else {
        -1
    }
}

pub(super) fn write_all(handle: Handle, mut data: &[u8]) -> bool {
    while !data.is_empty() {
        let Ok(chunk) = u32::try_from(data.len().min(u32::MAX as usize)) else {
            return false;
        };
        let mut written = 0_u32;
        let ok = unsafe {
            WriteFile(
                handle,
                data.as_ptr(),
                chunk,
                &raw mut written,
                ptr::null_mut(),
            )
        };
        if ok == 0 || written == 0 {
            return false;
        }
        let Ok(done) = usize::try_from(written) else {
            return false;
        };
        let Some(rest) = data.get(done..) else {
            return false;
        };
        data = rest;
    }
    true
}

pub fn mmap_open(path: &[u8]) -> Option<(*mut u8, usize)> {
    let name = wide(path)?;
    let file = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ_WRITE,
            ptr::null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_SEQUENTIAL_SCAN,
            ptr::null_mut(),
        )
    };
    if file.is_null() || file.addr() == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut size = 0_i64;
    let sized = unsafe { GetFileSizeEx(file, &raw mut size) } != 0;
    let len = usize::try_from(size).ok().filter(|value| *value > 0);
    if !sized || len.is_none() {
        unsafe {
            CloseHandle(file.addr());
        }
        return None;
    }
    let mapping =
        unsafe { CreateFileMappingW(file, ptr::null_mut(), PAGE_READONLY, 0, 0, ptr::null()) };
    let view = if mapping.is_null() {
        None
    } else {
        let mapped = unsafe { MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0) };
        unsafe {
            CloseHandle(mapping.addr());
        }
        (!mapped.is_null()).then_some(mapped.cast::<u8>())
    };
    unsafe {
        CloseHandle(file.addr());
    }
    view.zip(len)
}

pub fn mmap_close(pointer: *mut u8, len: usize) {
    if pointer.is_null() || len == 0 {
        return;
    }
    unsafe {
        UnmapViewOfFile(pointer.cast::<c_void>());
    }
}

pub fn console_write(data: &[u8]) {
    let handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    if handle.is_null() || handle.addr() == INVALID_HANDLE_VALUE {
        return;
    }
    let _ = write_all(handle, data);
}

pub fn print_i64(value: i64) {
    let mut buffer = [0_u8; 24];
    let base = buffer.as_mut_ptr();
    let total = buffer.len();
    let mut cursor = total;
    unsafe {
        cursor -= 1;
        base.add(cursor).write(b'\n');
        let negative = value < 0;
        let mut magnitude = value.unsigned_abs();
        loop {
            cursor -= 1;
            let digit = u8::try_from(magnitude % 10).unwrap_or(0);
            base.add(cursor).write(b'0' + digit);
            magnitude /= 10;
            if magnitude == 0 {
                break;
            }
        }
        if negative {
            cursor -= 1;
            base.add(cursor).write(b'-');
        }
        let text = core::slice::from_raw_parts(base.add(cursor), total - cursor);
        console_write(text);
    }
}

pub fn read_byte() -> i32 {
    let handle = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
    if handle.is_null() || handle.addr() == INVALID_HANDLE_VALUE {
        return -1;
    }
    let mut byte = 0_u8;
    let mut read = 0_u32;
    let ok = unsafe { ReadFile(handle, &raw mut byte, 1, &raw mut read, ptr::null_mut()) };
    if ok == 0 || read != 1 {
        return -1;
    }
    i32::from(byte)
}

pub(super) fn reserve_pages(bytes: usize) -> *mut u8 {
    unsafe {
        VirtualAlloc(
            ptr::null_mut(),
            bytes,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        )
    }
}

pub(super) fn release_pages(pointer: *mut u8, _bytes: usize) {
    unsafe {
        VirtualFree(pointer, 0, MEM_RELEASE);
    }
}

pub use super::arena::{alloc, free};

pub fn exit(code: i32) -> ! {
    unsafe { ExitProcess(code.cast_unsigned()) }
}

pub fn monotonic_ms() -> i64 {
    i64::try_from(unsafe { GetTickCount64() }).unwrap_or(i64::MAX)
}

pub fn trim_working_set() {
    let process = unsafe { GetCurrentProcess() };
    unsafe {
        SetProcessWorkingSetSize(process, usize::MAX, usize::MAX);
    }
}

pub fn spawn(start: extern "system" fn(*mut c_void) -> u32, parameter: *mut c_void) -> Handle {
    unsafe {
        CreateThread(
            ptr::null_mut(),
            0,
            Some(start),
            parameter,
            0,
            ptr::null_mut(),
        )
    }
}

pub fn join(handle: Handle) {
    if handle.is_null() {
        return;
    }
    unsafe {
        WaitForSingleObject(handle, 0xFFFF_FFFF);
        CloseHandle(handle.addr());
    }
}

pub fn wait_on_address(address: *const u32, expected: u32, millis: u32) -> bool {
    unsafe {
        WaitOnAddress(
            address.cast::<c_void>(),
            (&raw const expected).cast::<c_void>(),
            4,
            millis,
        ) != 0
    }
}

pub fn wake_all(address: *const u32) {
    unsafe {
        WakeByAddressAll(address.cast::<c_void>());
    }
}

pub fn pause() {
    #[cfg(target_arch = "x86_64")]
    {
        core::arch::x86_64::_mm_pause();
    }
    #[cfg(not(target_arch = "x86_64"))]
    core::hint::spin_loop();
}
