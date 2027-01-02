use crate::error::SysError;

type BinaryFn = extern "C" fn(u64, u64) -> u64;
type NullaryFn = extern "C" fn() -> u64;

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

    pub fn from_code_reloc(
        code: &[u8],
        pointers: &[(usize, usize)],
        slots: &[(usize, usize)],
        data_offset: usize,
    ) -> Result<Self, SysError> {
        if code.is_empty() {
            return Err(SysError::new("jit_alloc", 22));
        }
        let ptr = raw_alloc(code.len())?;
        unsafe {
            std::ptr::copy_nonoverlapping(code.as_ptr(), ptr, code.len());
        }
        let base = ptr as usize;
        for (position, target) in pointers {
            let address = base.wrapping_add(*target);
            if !patch_u64(ptr, code.len(), *position, address) {
                unsafe {
                    raw_free(ptr, code.len());
                }
                return Err(SysError::new("jit_reloc", 14));
            }
        }
        for (position, address) in slots {
            if !patch_u64(ptr, code.len(), *position, *address) {
                unsafe {
                    raw_free(ptr, code.len());
                }
                return Err(SysError::new("jit_slot", 14));
            }
        }
        if let Err(error) = raw_protect_parts(ptr, code.len(), data_offset) {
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

    pub fn call_binary(&self, first: u64, second: u64) -> u64 {
        let function: BinaryFn = unsafe { std::mem::transmute::<*mut u8, BinaryFn>(self.ptr) };
        function(first, second)
    }

    pub fn call_u64(&self) -> u64 {
        let function: NullaryFn = unsafe { std::mem::transmute::<*mut u8, NullaryFn>(self.ptr) };
        function()
    }
}

fn patch_u64(ptr: *mut u8, len: usize, position: usize, value: usize) -> bool {
    let Some(end) = position.checked_add(8) else {
        return false;
    };
    if end > len {
        return false;
    }
    let bytes = (value as u64).to_le_bytes();
    for (offset, byte) in bytes.iter().enumerate() {
        unsafe {
            *ptr.add(position + offset) = *byte;
        }
    }
    true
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
const PAGE_EXECUTE_READWRITE: u32 = 0x40;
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
    #[link_name = "LoadLibraryA"]
    fn raw_load_library(name: *const std::ffi::c_char) -> *mut std::ffi::c_void;
    #[link_name = "GetProcAddress"]
    fn raw_get_proc_address(
        module: *mut std::ffi::c_void,
        name: *const std::ffi::c_char,
    ) -> *mut std::ffi::c_void;
}

#[cfg(windows)]
pub fn resolve_export(module: &str, name: &str) -> Option<usize> {
    let module_text = std::ffi::CString::new(module).ok()?;
    let name_text = std::ffi::CString::new(name).ok()?;
    let handle = unsafe { raw_load_library(module_text.as_ptr()) };
    if handle.is_null() {
        return None;
    }
    let address = unsafe { raw_get_proc_address(handle, name_text.as_ptr()) };
    if address.is_null() {
        None
    } else {
        Some(address as usize)
    }
}

#[cfg(not(windows))]
pub fn resolve_export(_module: &str, _name: &str) -> Option<usize> {
    None
}

#[cfg(windows)]
fn raw_alloc(len: usize) -> Result<*mut u8, SysError> {
    let ptr = unsafe {
        raw_virtual_alloc(
            std::ptr::null_mut(),
            len,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_EXECUTE_READWRITE,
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
fn raw_protect(ptr: *mut u8, len: usize, protect: u32) -> Result<(), SysError> {
    if len == 0 {
        return Ok(());
    }
    let mut old = 0_u32;
    let ok = unsafe { raw_virtual_protect(ptr, len, protect, &raw mut old) };
    if ok == 0 {
        return Err(SysError::new("VirtualProtect", unsafe {
            raw_last_error().cast_signed()
        }));
    }
    Ok(())
}

#[cfg(windows)]
const PAGE_READWRITE_PROTECT: u32 = 0x04;

#[cfg(windows)]
fn raw_protect_parts(ptr: *mut u8, len: usize, data_offset: usize) -> Result<(), SysError> {
    let data_start = data_offset.min(len);
    raw_protect(ptr, data_start, PAGE_EXECUTE_READ)?;
    if len > data_start {
        raw_protect(
            unsafe { ptr.add(data_start) },
            len - data_start,
            PAGE_READWRITE_PROTECT,
        )?;
    }
    Ok(())
}

#[cfg(unix)]
fn raw_protect_parts(ptr: *mut u8, len: usize, data_offset: usize) -> Result<(), SysError> {
    let data_start = data_offset.min(len);
    if data_start > 0 {
        let code = unsafe { mprotect(ptr, data_start, PROT_READ | PROT_EXEC) };
        if code != 0 {
            return Err(SysError::new("mprotect", 1));
        }
    }
    if len > data_start {
        let data = unsafe {
            mprotect(
                ptr.add(data_start),
                len - data_start,
                PROT_READ | PROT_WRITE,
            )
        };
        if data != 0 {
            return Err(SysError::new("mprotect", 1));
        }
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
        address: *mut std::ffi::c_void,
        length: usize,
        protect: i32,
        flags: i32,
        fd: i32,
        offset: i64,
    ) -> *mut std::ffi::c_void;
    fn mprotect(address: *mut u8, length: usize, protect: i32) -> i32;
    fn munmap(address: *mut std::ffi::c_void, length: usize) -> i32;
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
    if ptr.addr() == usize::MAX {
        return Err(SysError::new("mmap", 12));
    }
    Ok(ptr.cast::<u8>())
}

#[cfg(unix)]
fn raw_make_executable(ptr: *mut u8, len: usize) -> Result<(), SysError> {
    let result = unsafe { mprotect(ptr, len, PROT_READ | PROT_EXEC) };
    if result != 0 {
        return Err(SysError::new("mprotect", 1));
    }
    Ok(())
}

#[cfg(windows)]
fn raw_make_executable(ptr: *mut u8, len: usize) -> Result<(), SysError> {
    raw_protect(ptr, len, PAGE_EXECUTE_READ)
}

#[cfg(unix)]
unsafe fn raw_free(ptr: *mut u8, len: usize) {
    unsafe {
        munmap(ptr.cast::<std::ffi::c_void>(), len);
    }
}
