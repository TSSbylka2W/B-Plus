use core::ffi::c_void;

pub type Handle = *mut c_void;

pub const INVALID_HANDLE_VALUE: usize = usize::MAX;
pub const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5;
pub const STD_INPUT_HANDLE: u32 = 0xFFFF_FFF6;
pub const GENERIC_READ: u32 = 0x8000_0000;
pub const GENERIC_WRITE: u32 = 0x4000_0000;
pub const FILE_APPEND_DATA: u32 = 0x0000_0004;
pub const FILE_SHARE_READ_WRITE: u32 = 3;
pub const CREATE_ALWAYS: u32 = 2;
pub const OPEN_EXISTING: u32 = 3;
pub const OPEN_ALWAYS: u32 = 4;
pub const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
pub const FILE_FLAG_SEQUENTIAL_SCAN: u32 = 0x0800_0000;
pub const PAGE_READONLY: u32 = 0x02;
pub const FILE_MAP_READ: u32 = 0x0004;
pub const CP_UTF8: u32 = 65_001;
pub const MEM_COMMIT: u32 = 0x1000;
pub const MEM_RESERVE: u32 = 0x2000;
pub const MEM_RELEASE: u32 = 0x8000;
pub const PAGE_READWRITE: u32 = 0x04;

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetStdHandle(which: u32) -> Handle;
    pub fn WriteFile(
        handle: Handle,
        buffer: *const u8,
        length: u32,
        written: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    pub fn ReadFile(
        handle: Handle,
        buffer: *mut u8,
        length: u32,
        read: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    pub fn ExitProcess(code: u32) -> !;
    pub fn VirtualAlloc(
        address: *mut u8,
        bytes: usize,
        allocation: u32,
        protection: u32,
    ) -> *mut u8;
    pub fn VirtualFree(address: *mut u8, bytes: usize, free_type: u32) -> i32;
    pub fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        security: *mut c_void,
        disposition: u32,
        flags: u32,
        template: *mut c_void,
    ) -> Handle;
    pub fn CreateFileMappingW(
        file: Handle,
        security: *mut c_void,
        protect: u32,
        max_high: u32,
        max_low: u32,
        name: *const u16,
    ) -> Handle;
    pub fn MapViewOfFile(
        mapping: Handle,
        access: u32,
        offset_high: u32,
        offset_low: u32,
        bytes: usize,
    ) -> *mut c_void;
    pub fn UnmapViewOfFile(address: *const c_void) -> i32;
    pub fn GetFileSizeEx(file: Handle, size: *mut i64) -> i32;
    pub fn DeleteFileW(name: *const u16) -> i32;
    pub fn CloseHandle(handle: usize) -> i32;
    pub fn MultiByteToWideChar(
        page: u32,
        flags: u32,
        source: *const u8,
        source_len: i32,
        target: *mut u16,
        target_len: i32,
    ) -> i32;
    pub fn CreateThread(
        attributes: *mut c_void,
        stack: usize,
        start: Option<extern "system" fn(*mut c_void) -> u32>,
        parameter: *mut c_void,
        flags: u32,
        thread_id: *mut u32,
    ) -> Handle;
    pub fn WaitForSingleObject(handle: Handle, millis: u32) -> u32;
    pub fn SetProcessWorkingSetSize(process: Handle, minimum: usize, maximum: usize) -> i32;
    pub fn GetCurrentProcess() -> Handle;
    pub fn GetTickCount64() -> u64;
}

#[link(name = "synchronization")]
unsafe extern "system" {
    pub fn WaitOnAddress(
        address: *const c_void,
        expected: *const c_void,
        size: usize,
        millis: u32,
    ) -> i32;
    pub fn WakeByAddressAll(address: *const c_void);
}
