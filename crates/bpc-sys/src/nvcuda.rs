use crate::error::SysError;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr;

const CUDA_SUCCESS: c_int = 0;

#[cfg(windows)]
fn load_library() -> Option<*mut c_void> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryA(name: *const c_char) -> *mut c_void;
    }
    let name = b"nvcuda.dll\0";
    let handle = unsafe { LoadLibraryA(name.as_ptr().cast::<c_char>()) };
    (!handle.is_null()).then_some(handle)
}

#[cfg(unix)]
fn load_library() -> Option<*mut c_void> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[link(name = "dl")]
    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    }
    const RTLD_NOW: c_int = 2;
    let mut handle = unsafe { dlopen(b"libcuda.so.1\0".as_ptr().cast::<c_char>(), RTLD_NOW) };
    if handle.is_null() {
        handle = unsafe { dlopen(b"libcuda.so\0".as_ptr().cast::<c_char>(), RTLD_NOW) };
    }
    (!handle.is_null()).then_some(handle)
}

#[cfg(not(any(windows, unix)))]
fn load_library() -> Option<*mut c_void> {
    None
}

#[cfg(windows)]
fn resolve_symbol(handle: *mut c_void, name: &str) -> Option<*mut c_void> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    let text = CString::new(name).ok()?;
    let address = unsafe { GetProcAddress(handle, text.as_ptr()) };
    (!address.is_null()).then_some(address)
}

#[cfg(unix)]
fn resolve_symbol(handle: *mut c_void, name: &str) -> Option<*mut c_void> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[link(name = "dl")]
    unsafe extern "C" {
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    unsafe extern "C" {
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }
    let text = CString::new(name).ok()?;
    let address = unsafe { dlsym(handle, text.as_ptr()) };
    (!address.is_null()).then_some(address)
}

#[cfg(not(any(windows, unix)))]
fn resolve_symbol(_handle: *mut c_void, _name: &str) -> Option<*mut c_void> {
    None
}

struct DriverApi {
    init: unsafe extern "system" fn(u32) -> c_int,
    device_get_count: unsafe extern "system" fn(*mut c_int) -> c_int,
    device_get: unsafe extern "system" fn(*mut c_int, c_int) -> c_int,
    device_get_name: unsafe extern "system" fn(*mut c_char, c_int, c_int) -> c_int,
    device_compute_capability: unsafe extern "system" fn(*mut c_int, *mut c_int, c_int) -> c_int,
    device_primary_ctx_retain: unsafe extern "system" fn(*mut *mut c_void, c_int) -> c_int,
    device_primary_ctx_release: unsafe extern "system" fn(c_int) -> c_int,
    ctx_set_current: unsafe extern "system" fn(*mut c_void) -> c_int,
    ctx_synchronize: unsafe extern "system" fn() -> c_int,
    module_load_data: unsafe extern "system" fn(*mut *mut c_void, *const c_void) -> c_int,
    module_unload: unsafe extern "system" fn(*mut c_void) -> c_int,
    module_get_function:
        unsafe extern "system" fn(*mut *mut c_void, *mut c_void, *const c_char) -> c_int,
    mem_alloc: unsafe extern "system" fn(*mut u64, usize) -> c_int,
    mem_free: unsafe extern "system" fn(u64) -> c_int,
    memcpy_h2d: unsafe extern "system" fn(u64, *const c_void, usize) -> c_int,
    memcpy_d2h: unsafe extern "system" fn(*mut c_void, u64, usize) -> c_int,
    launch_kernel: unsafe extern "system" fn(
        *mut c_void,
        u32,
        u32,
        u32,
        u32,
        u32,
        u32,
        u32,
        *mut c_void,
        *mut *mut c_void,
        *mut *mut c_void,
    ) -> c_int,
    event_create: unsafe extern "system" fn(*mut *mut c_void, u32) -> c_int,
    event_destroy: unsafe extern "system" fn(*mut c_void) -> c_int,
    event_record: unsafe extern "system" fn(*mut c_void, *mut c_void) -> c_int,
    event_synchronize: unsafe extern "system" fn(*mut c_void) -> c_int,
    event_elapsed_time: unsafe extern "system" fn(*mut f32, *mut c_void, *mut c_void) -> c_int,
    host_alloc: unsafe extern "system" fn(*mut *mut c_void, usize, u32) -> c_int,
    host_free: unsafe extern "system" fn(*mut c_void) -> c_int,
    stream_create: unsafe extern "system" fn(*mut *mut c_void, u32) -> c_int,
    stream_destroy: unsafe extern "system" fn(*mut c_void) -> c_int,
    stream_synchronize: unsafe extern "system" fn(*mut c_void) -> c_int,
    memcpy_h2d_async:
        unsafe extern "system" fn(u64, *const c_void, usize, *mut c_void) -> c_int,
    memcpy_d2h_async: unsafe extern "system" fn(*mut c_void, u64, usize, *mut c_void) -> c_int,
}

fn symbol<T>(handle: *mut c_void, names: &[&str], operation: &'static str) -> Result<T, SysError> {
    for name in names {
        if let Some(address) = resolve_symbol(handle, name) {
            return Ok(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&address) });
        }
    }
    Err(SysError::new(operation, 2))
}

impl DriverApi {
    fn load(handle: *mut c_void) -> Result<Self, SysError> {
        Ok(Self {
            init: symbol(handle, &["cuInit"], "cuInit")?,
            device_get_count: symbol(handle, &["cuDeviceGetCount"], "cuDeviceGetCount")?,
            device_get: symbol(handle, &["cuDeviceGet"], "cuDeviceGet")?,
            device_get_name: symbol(handle, &["cuDeviceGetName"], "cuDeviceGetName")?,
            device_compute_capability: symbol(
                handle,
                &["cuDeviceComputeCapability"],
                "cuDeviceComputeCapability",
            )?,
            device_primary_ctx_retain: symbol(
                handle,
                &["cuDevicePrimaryCtxRetain"],
                "cuDevicePrimaryCtxRetain",
            )?,
            device_primary_ctx_release: symbol(
                handle,
                &["cuDevicePrimaryCtxRelease_v2", "cuDevicePrimaryCtxRelease"],
                "cuDevicePrimaryCtxRelease",
            )?,
            ctx_set_current: symbol(handle, &["cuCtxSetCurrent"], "cuCtxSetCurrent")?,
            ctx_synchronize: symbol(handle, &["cuCtxSynchronize"], "cuCtxSynchronize")?,
            module_load_data: symbol(handle, &["cuModuleLoadData"], "cuModuleLoadData")?,
            module_unload: symbol(handle, &["cuModuleUnload"], "cuModuleUnload")?,
            module_get_function: symbol(
                handle,
                &["cuModuleGetFunction"],
                "cuModuleGetFunction",
            )?,
            mem_alloc: symbol(handle, &["cuMemAlloc_v2", "cuMemAlloc"], "cuMemAlloc")?,
            mem_free: symbol(handle, &["cuMemFree_v2", "cuMemFree"], "cuMemFree")?,
            memcpy_h2d: symbol(handle, &["cuMemcpyHtoD_v2", "cuMemcpyHtoD"], "cuMemcpyHtoD")?,
            memcpy_d2h: symbol(handle, &["cuMemcpyDtoH_v2", "cuMemcpyDtoH"], "cuMemcpyDtoH")?,
            launch_kernel: symbol(handle, &["cuLaunchKernel"], "cuLaunchKernel")?,
            event_create: symbol(handle, &["cuEventCreate"], "cuEventCreate")?,
            event_destroy: symbol(
                handle,
                &["cuEventDestroy_v2", "cuEventDestroy"],
                "cuEventDestroy",
            )?,
            event_record: symbol(handle, &["cuEventRecord"], "cuEventRecord")?,
            event_synchronize: symbol(handle, &["cuEventSynchronize"], "cuEventSynchronize")?,
            event_elapsed_time: symbol(handle, &["cuEventElapsedTime"], "cuEventElapsedTime")?,
            host_alloc: symbol(handle, &["cuMemHostAlloc"], "cuMemHostAlloc")?,
            host_free: symbol(handle, &["cuMemFreeHost"], "cuMemFreeHost")?,
            stream_create: symbol(handle, &["cuStreamCreate"], "cuStreamCreate")?,
            stream_destroy: symbol(
                handle,
                &["cuStreamDestroy_v2", "cuStreamDestroy"],
                "cuStreamDestroy",
            )?,
            stream_synchronize: symbol(handle, &["cuStreamSynchronize"], "cuStreamSynchronize")?,
            memcpy_h2d_async: symbol(
                handle,
                &["cuMemcpyHtoDAsync_v2", "cuMemcpyHtoDAsync"],
                "cuMemcpyHtoDAsync",
            )?,
            memcpy_d2h_async: symbol(
                handle,
                &["cuMemcpyDtoHAsync_v2", "cuMemcpyDtoHAsync"],
                "cuMemcpyDtoHAsync",
            )?,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CudaDeviceInfo {
    pub index: i32,
    pub name: String,
    pub major: i32,
    pub minor: i32,
}

pub struct NvCuda {
    library: *mut c_void,
    api: DriverApi,
    context: std::cell::RefCell<Option<(i32, *mut c_void)>>,
}

pub struct CudaModule<'a> {
    cuda: &'a NvCuda,
    raw: *mut c_void,
}

#[derive(Clone, Copy)]
pub struct CudaFunction<'a> {
    cuda: &'a NvCuda,
    raw: *mut c_void,
}

#[derive(Clone, Copy, Debug)]
pub enum KernelArgument {
    U32(u32),
    I32(i32),
    U64(u64),
    I64(i64),
    F32(f32),
    F64(f64),
    DevicePtr(u64),
}

pub struct DeviceBuffer<'a> {
    cuda: &'a NvCuda,
    pointer: u64,
    len: usize,
}

pub struct CudaEvent<'a> {
    cuda: &'a NvCuda,
    raw: *mut c_void,
}

#[cfg(test)]
mod tests;
mod nvcuda_async;
mod nvcuda_part1;
mod nvcuda_part2;
