use crate::error::SysError;
use crate::platform;

pub struct MappedFile {
    ptr: *mut u8,
    len: usize,
}

impl MappedFile {
    pub fn open(path: &[u8]) -> Result<Self, SysError> {
        platform::mmap_open(path)
            .map(|(ptr, len)| Self { ptr, len })
            .ok_or(SysError::new("mmap_open", 2))
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn as_slice(&self) -> &[u8] {
        unsafe { core::slice::from_raw_parts(self.ptr, self.len) }
    }
    pub(crate) fn into_raw(self) -> (*mut u8, usize) {
        let ptr = self.ptr;
        let len = self.len;
        core::mem::forget(self);
        (ptr, len)
    }
    pub(crate) fn from_raw(ptr: *mut u8, len: usize) -> Option<Self> {
        if ptr.is_null() || len == 0 {
            None
        } else {
            Some(Self { ptr, len })
        }
    }
}

impl Drop for MappedFile {
    fn drop(&mut self) {
        platform::mmap_close(self.ptr, self.len);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_rt_mmap_open(
    path_ptr: *const u8,
    path_len: usize,
    out_len: *mut usize,
) -> *mut u8 {
    if out_len.is_null() {
        return core::ptr::null_mut();
    }
    let path: &[u8] = if path_len == 0 {
        &[]
    } else if path_ptr.is_null() {
        return core::ptr::null_mut();
    } else {
        unsafe { core::slice::from_raw_parts(path_ptr, path_len) }
    };
    let Ok(mapped) = MappedFile::open(path) else {
        return core::ptr::null_mut();
    };
    let (raw, len) = mapped.into_raw();
    unsafe {
        out_len.write(len);
    }
    raw
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_rt_mmap_close(ptr: *mut u8, len: usize) {
    drop(MappedFile::from_raw(ptr, len));
}
