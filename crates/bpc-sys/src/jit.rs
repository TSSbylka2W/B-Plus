use crate::error::SysError;

type BinaryFn = extern "C" fn(u64, u64) -> u64;

pub struct ExecutablePage {
    ptr: *mut u8,
    len: usize,
}

impl ExecutablePage {
    pub fn from_code(code: &[u8]) -> Result<Self, SysError> {
        if code.is_empty() {
            return Err(SysError::new("jit_alloc", 22));
        }
        let ptr = raw_alloc(code.len())?;
        unsafe {
            std::ptr::copy_nonoverlapping(code.as_ptr(), ptr, code.len());
        }
        if let Err(error) = raw_make_executable(ptr, code.len()) {
            unsafe {
                raw_free(ptr, code.len());
            }
            return Err(error);
        }
        Ok(Self {
            ptr,
            len: code.len(),
        })
    }

    pub const fn len(&self) -> usize {
        self.len
    }

    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn call_binary(&self, first: u64, second: u64) -> u64 {
        let function: BinaryFn = unsafe { std::mem::transmute::<*mut u8, BinaryFn>(self.ptr) };
        function(first, second)
    }
}

impl Drop for ExecutablePage {
    fn drop(&mut self) {
        unsafe {
            raw_free(self.ptr, self.len);
        }
    }
}

#[cfg(windows)]
const MEM_COMMIT: u32 = 0x1000;
#[cfg(windows)]
const MEM_RESERVE: u32 = 0x2000;
#[cfg(windows)]
const MEM_RELEASE: u32 = 0x8000;
#[cfg(windows)]
const PAGE_READWRITE: u32 = 0x04;
#[cfg(windows)]
const PAGE_EXECUTE_READ: u32 = 0x20;

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    #[link_name = "VirtualAlloc"]
    fn raw_virtual_alloc(address: *mut u8, size: usize, kind: u32, protect: u32) -> *mut u8;
    #[link_name = "VirtualProtect"]
    fn raw_virtual_protect(address: *mut u8, size: usize, protect: u32, old: *mut u32) -> i32;
    #[link_name = "VirtualFree"]
    fn raw_virtual_free(address: *mut u8, size: usize, kind: u32) -> i32;
    #[link_name = "GetLastError"]
    fn raw_last_error() -> u32;
}

#[cfg(windows)]
fn raw_alloc(len: usize) -> Result<*mut u8, SysError> {
    let ptr = unsafe {
        raw_virtual_alloc(
            std::ptr::null_mut(),
            len,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        )
    };
    if ptr.is_null() {
        return Err(SysError::new("VirtualAlloc", unsafe {
            raw_last_error().cast_signed()
        }));
    }
    Ok(ptr)
}

#[cfg(windows)]
fn raw_make_executable(ptr: *mut u8, len: usize) -> Result<(), SysError> {
    let mut old = 0_u32;
    let ok = unsafe { raw_virtual_protect(ptr, len, PAGE_EXECUTE_READ, &raw mut old) };
    if ok == 0 {
        return Err(SysError::new("VirtualProtect", unsafe {
            raw_last_error().cast_signed()
        }));
    }
    Ok(())
}

#[cfg(windows)]
unsafe fn raw_free(ptr: *mut u8, _len: usize) {
    unsafe {
        raw_virtual_free(ptr, 0, MEM_RELEASE);
    }
}

#[cfg(unix)]
const PROT_READ: i32 = 1;
#[cfg(unix)]
const PROT_WRITE: i32 = 2;
#[cfg(unix)]
const PROT_EXEC: i32 = 4;
#[cfg(unix)]
const MAP_PRIVATE: i32 = 2;
#[cfg(unix)]
const MAP_ANONYMOUS: i32 = 0x20;

#[cfg(unix)]
unsafe extern "C" {
    fn mmap(
        address: *mut u8,
        length: usize,
        protect: i32,
        flags: i32,
        fd: i32,
        offset: i64,
    ) -> *mut u8;
    fn mprotect(address: *mut u8, length: usize, protect: i32) -> i32;
    fn munmap(address: *mut u8, length: usize) -> i32;
}

#[cfg(unix)]
fn raw_alloc(len: usize) -> Result<*mut u8, SysError> {
    let ptr = unsafe {
        mmap(
            std::ptr::null_mut(),
            len,
            PROT_READ | PROT_WRITE,
            MAP_PRIVATE | MAP_ANONYMOUS,
            -1,
            0,
        )
    };
    if ptr == usize::MAX as *mut u8 {
        return Err(SysError::new("mmap", 12));
    }
    Ok(ptr)
}

#[cfg(unix)]
fn raw_make_executable(ptr: *mut u8, len: usize) -> Result<(), SysError> {
    let result = unsafe { mprotect(ptr, len, PROT_READ | PROT_EXEC) };
    if result != 0 {
        return Err(SysError::new("mprotect", 1));
    }
    Ok(())
}

#[cfg(unix)]
unsafe fn raw_free(ptr: *mut u8, len: usize) {
    unsafe {
        munmap(ptr, len);
    }
}
