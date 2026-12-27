#![allow(unsafe_code)]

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

#[allow(clippy::struct_field_names)]
struct DriverApi {
    cu_init: unsafe extern "system" fn(u32) -> c_int,
    cu_device_get_count: unsafe extern "system" fn(*mut c_int) -> c_int,
    cu_device_get: unsafe extern "system" fn(*mut c_int, c_int) -> c_int,
    cu_device_get_name: unsafe extern "system" fn(*mut c_char, c_int, c_int) -> c_int,
    cu_device_compute_capability: unsafe extern "system" fn(*mut c_int, *mut c_int, c_int) -> c_int,
    cu_device_primary_ctx_retain: unsafe extern "system" fn(*mut *mut c_void, c_int) -> c_int,
    cu_device_primary_ctx_release: unsafe extern "system" fn(c_int) -> c_int,
    cu_ctx_set_current: unsafe extern "system" fn(*mut c_void) -> c_int,
    cu_ctx_synchronize: unsafe extern "system" fn() -> c_int,
    cu_module_load_data: unsafe extern "system" fn(*mut *mut c_void, *const c_void) -> c_int,
    cu_module_unload: unsafe extern "system" fn(*mut c_void) -> c_int,
    cu_module_get_function:
        unsafe extern "system" fn(*mut *mut c_void, *mut c_void, *const c_char) -> c_int,
    cu_mem_alloc: unsafe extern "system" fn(*mut u64, usize) -> c_int,
    cu_mem_free: unsafe extern "system" fn(u64) -> c_int,
    cu_memcpy_h2d: unsafe extern "system" fn(u64, *const c_void, usize) -> c_int,
    cu_memcpy_d2h: unsafe extern "system" fn(*mut c_void, u64, usize) -> c_int,
    cu_launch_kernel: unsafe extern "system" fn(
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
    cu_event_create: unsafe extern "system" fn(*mut *mut c_void, u32) -> c_int,
    cu_event_destroy: unsafe extern "system" fn(*mut c_void) -> c_int,
    cu_event_record: unsafe extern "system" fn(*mut c_void, *mut c_void) -> c_int,
    cu_event_synchronize: unsafe extern "system" fn(*mut c_void) -> c_int,
    cu_event_elapsed_time: unsafe extern "system" fn(*mut f32, *mut c_void, *mut c_void) -> c_int,
}

fn symbol<T>(handle: *mut c_void, names: &[&str], operation: &'static str) -> Result<T, SysError> {
    for name in names {
        if let Some(address) = resolve_symbol(handle, name) {
            // SAFETY: resolved CUDA driver entry points share the documented C ABI.
            return Ok(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&address) });
        }
    }
    Err(SysError::new(operation, 2))
}

impl DriverApi {
    fn load(handle: *mut c_void) -> Result<Self, SysError> {
        Ok(Self {
            cu_init: symbol(handle, &["cuInit"], "cuInit")?,
            cu_device_get_count: symbol(handle, &["cuDeviceGetCount"], "cuDeviceGetCount")?,
            cu_device_get: symbol(handle, &["cuDeviceGet"], "cuDeviceGet")?,
            cu_device_get_name: symbol(handle, &["cuDeviceGetName"], "cuDeviceGetName")?,
            cu_device_compute_capability: symbol(
                handle,
                &["cuDeviceComputeCapability"],
                "cuDeviceComputeCapability",
            )?,
            cu_device_primary_ctx_retain: symbol(
                handle,
                &["cuDevicePrimaryCtxRetain"],
                "cuDevicePrimaryCtxRetain",
            )?,
            cu_device_primary_ctx_release: symbol(
                handle,
                &["cuDevicePrimaryCtxRelease_v2", "cuDevicePrimaryCtxRelease"],
                "cuDevicePrimaryCtxRelease",
            )?,
            cu_ctx_set_current: symbol(handle, &["cuCtxSetCurrent"], "cuCtxSetCurrent")?,
            cu_ctx_synchronize: symbol(handle, &["cuCtxSynchronize"], "cuCtxSynchronize")?,
            cu_module_load_data: symbol(handle, &["cuModuleLoadData"], "cuModuleLoadData")?,
            cu_module_unload: symbol(handle, &["cuModuleUnload"], "cuModuleUnload")?,
            cu_module_get_function: symbol(
                handle,
                &["cuModuleGetFunction"],
                "cuModuleGetFunction",
            )?,
            cu_mem_alloc: symbol(handle, &["cuMemAlloc_v2", "cuMemAlloc"], "cuMemAlloc")?,
            cu_mem_free: symbol(handle, &["cuMemFree_v2", "cuMemFree"], "cuMemFree")?,
            cu_memcpy_h2d: symbol(handle, &["cuMemcpyHtoD_v2", "cuMemcpyHtoD"], "cuMemcpyHtoD")?,
            cu_memcpy_d2h: symbol(handle, &["cuMemcpyDtoH_v2", "cuMemcpyDtoH"], "cuMemcpyDtoH")?,
            cu_launch_kernel: symbol(handle, &["cuLaunchKernel"], "cuLaunchKernel")?,
            cu_event_create: symbol(handle, &["cuEventCreate"], "cuEventCreate")?,
            cu_event_destroy: symbol(
                handle,
                &["cuEventDestroy_v2", "cuEventDestroy"],
                "cuEventDestroy",
            )?,
            cu_event_record: symbol(handle, &["cuEventRecord"], "cuEventRecord")?,
            cu_event_synchronize: symbol(handle, &["cuEventSynchronize"], "cuEventSynchronize")?,
            cu_event_elapsed_time: symbol(handle, &["cuEventElapsedTime"], "cuEventElapsedTime")?,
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

impl NvCuda {
    pub fn load() -> Result<Self, SysError> {
        let library = load_library().ok_or_else(|| SysError::new("nvcuda_load", 2))?;
        let api = DriverApi::load(library)?;
        Ok(Self {
            library,
            api,
            context: std::cell::RefCell::new(None),
        })
    }

    fn check(operation: &'static str, code: c_int) -> Result<(), SysError> {
        if code == CUDA_SUCCESS {
            Ok(())
        } else {
            Err(SysError::new(operation, code))
        }
    }

    pub fn init(&self) -> Result<(), SysError> {
        let code = unsafe { (self.api.cu_init)(0) };
        Self::check("cuInit", code)
    }

    pub fn device_count(&self) -> Result<usize, SysError> {
        let mut count: c_int = 0;
        let code = unsafe { (self.api.cu_device_get_count)(&raw mut count) };
        Self::check("cuDeviceGetCount", code)?;
        usize::try_from(count).map_err(|_| SysError::new("cuDeviceGetCount", 22))
    }

    pub fn device_info(&self, index: i32) -> Result<CudaDeviceInfo, SysError> {
        let mut device: c_int = 0;
        let code = unsafe { (self.api.cu_device_get)(&raw mut device, index) };
        Self::check("cuDeviceGet", code)?;
        let mut name = [0_i8; 256];
        let code = unsafe { (self.api.cu_device_get_name)(name.as_mut_ptr(), 256, device) };
        Self::check("cuDeviceGetName", code)?;
        let name = unsafe { CStr::from_ptr(name.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        let mut major: c_int = 0;
        let mut minor: c_int = 0;
        let code = unsafe {
            (self.api.cu_device_compute_capability)(&raw mut major, &raw mut minor, device)
        };
        Self::check("cuDeviceComputeCapability", code)?;
        Ok(CudaDeviceInfo {
            index,
            name,
            major,
            minor,
        })
    }

    pub fn first_device(&self) -> Result<CudaDeviceInfo, SysError> {
        self.init()?;
        let count = self.device_count()?;
        if count == 0 {
            return Err(SysError::new("cuDeviceGetCount", 19));
        }
        self.device_info(0)
    }

    pub fn activate_device(&self, device: i32) -> Result<(), SysError> {
        let mut context: *mut c_void = ptr::null_mut();
        let code = unsafe { (self.api.cu_device_primary_ctx_retain)(&raw mut context, device) };
        Self::check("cuDevicePrimaryCtxRetain", code)?;
        let code = unsafe { (self.api.cu_ctx_set_current)(context) };
        Self::check("cuCtxSetCurrent", code)?;
        let previous = self.context.replace(Some((device, context)));
        if let Some((old_device, old_context)) = previous {
            let _ = old_context;
            let code = unsafe { (self.api.cu_device_primary_ctx_release)(old_device) };
            let _ = code;
        }
        Ok(())
    }

    fn release_context(&self) {
        if let Some((device, _context)) = self.context.borrow_mut().take() {
            let code = unsafe { (self.api.cu_device_primary_ctx_release)(device) };
            let _ = code;
        }
    }

    pub fn synchronize(&self) -> Result<(), SysError> {
        let code = unsafe { (self.api.cu_ctx_synchronize)() };
        Self::check("cuCtxSynchronize", code)
    }

    pub fn load_module<'a>(&'a self, image: &str) -> Result<CudaModule<'a>, SysError> {
        let mut bytes = image.as_bytes().to_vec();
        if !bytes.ends_with(&[0]) {
            bytes.push(0);
        }
        let mut module: *mut c_void = ptr::null_mut();
        let code = unsafe {
            (self.api.cu_module_load_data)(&raw mut module, bytes.as_ptr().cast::<c_void>())
        };
        drop(bytes);
        Self::check("cuModuleLoadData", code)?;
        Ok(CudaModule {
            cuda: self,
            raw: module,
        })
    }

    pub fn alloc(&self, len: usize) -> Result<u64, SysError> {
        let mut pointer: u64 = 0;
        let code = unsafe { (self.api.cu_mem_alloc)(&raw mut pointer, len.max(1)) };
        Self::check("cuMemAlloc", code)?;
        Ok(pointer)
    }

    pub fn free(&self, pointer: u64) -> Result<(), SysError> {
        let code = unsafe { (self.api.cu_mem_free)(pointer) };
        Self::check("cuMemFree", code)
    }

    pub fn copy_h2d(&self, destination: u64, bytes: &[u8]) -> Result<(), SysError> {
        let code = unsafe {
            (self.api.cu_memcpy_h2d)(destination, bytes.as_ptr().cast::<c_void>(), bytes.len())
        };
        Self::check("cuMemcpyHtoD", code)
    }

    pub fn copy_d2h(&self, destination: &mut [u8], source: u64) -> Result<(), SysError> {
        let code = unsafe {
            (self.api.cu_memcpy_d2h)(
                destination.as_mut_ptr().cast::<c_void>(),
                source,
                destination.len(),
            )
        };
        Self::check("cuMemcpyDtoH", code)
    }

    fn launch(
        &self,
        function: *mut c_void,
        grid: [u32; 3],
        block: [u32; 3],
        shared_bytes: u32,
        arguments: &[KernelArgument],
    ) -> Result<(), SysError> {
        let mut storage: Vec<u64> = Vec::with_capacity(arguments.len());
        for argument in arguments {
            match argument {
                KernelArgument::U32(value) => storage.push(u64::from(*value)),
                KernelArgument::I32(value) => {
                    storage.push(u64::from(u32::from_ne_bytes(value.to_ne_bytes())));
                }
                KernelArgument::U64(value) | KernelArgument::DevicePtr(value) => {
                    storage.push(*value);
                }
                KernelArgument::I64(value) => storage.push(value.cast_unsigned()),
                KernelArgument::F32(value) => {
                    storage.push(u64::from(u32::from_ne_bytes(value.to_ne_bytes())));
                }
                KernelArgument::F64(value) => storage.push(value.to_bits()),
            }
        }
        let mut pointers: Vec<*mut c_void> = storage
            .iter_mut()
            .map(|slot| ptr::from_mut(slot).cast::<c_void>())
            .collect();
        let code = unsafe {
            (self.api.cu_launch_kernel)(
                function,
                grid[0],
                grid[1],
                grid[2],
                block[0],
                block[1],
                block[2],
                shared_bytes,
                ptr::null_mut(),
                pointers.as_mut_ptr(),
                ptr::null_mut(),
            )
        };
        Self::check("cuLaunchKernel", code)
    }

    fn create_event(&self) -> Result<*mut c_void, SysError> {
        let mut event: *mut c_void = ptr::null_mut();
        let code = unsafe { (self.api.cu_event_create)(&raw mut event, 0) };
        Self::check("cuEventCreate", code)?;
        Ok(event)
    }

    fn destroy_event(&self, event: *mut c_void) -> Result<(), SysError> {
        let code = unsafe { (self.api.cu_event_destroy)(event) };
        Self::check("cuEventDestroy", code)
    }

    fn record_event(&self, event: *mut c_void) -> Result<(), SysError> {
        let code = unsafe { (self.api.cu_event_record)(event, ptr::null_mut()) };
        Self::check("cuEventRecord", code)
    }

    fn synchronize_event(&self, event: *mut c_void) -> Result<(), SysError> {
        let code = unsafe { (self.api.cu_event_synchronize)(event) };
        Self::check("cuEventSynchronize", code)
    }

    fn elapsed_time(&self, start: *mut c_void, end: *mut c_void) -> Result<f32, SysError> {
        let mut milliseconds: f32 = 0.0;
        let code = unsafe { (self.api.cu_event_elapsed_time)(&raw mut milliseconds, start, end) };
        Self::check("cuEventElapsedTime", code)?;
        Ok(milliseconds)
    }
}

impl Drop for NvCuda {
    fn drop(&mut self) {
        self.release_context();
        let _ = self.library;
    }
}

pub struct CudaModule<'a> {
    cuda: &'a NvCuda,
    raw: *mut c_void,
}

impl<'a> CudaModule<'a> {
    pub fn function(&self, name: &str) -> Result<CudaFunction<'a>, SysError> {
        let text = CString::new(name).map_err(|_| SysError::new("cuModuleGetFunction", 22))?;
        let mut function: *mut c_void = ptr::null_mut();
        let code = unsafe {
            (self.cuda.api.cu_module_get_function)(&raw mut function, self.raw, text.as_ptr())
        };
        NvCuda::check("cuModuleGetFunction", code)?;
        Ok(CudaFunction {
            cuda: self.cuda,
            raw: function,
        })
    }
}

impl Drop for CudaModule<'_> {
    fn drop(&mut self) {
        let code = unsafe { (self.cuda.api.cu_module_unload)(self.raw) };
        let _ = code;
    }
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

impl CudaFunction<'_> {
    pub fn launch(
        &self,
        grid: [u32; 3],
        block: [u32; 3],
        shared_bytes: u32,
        arguments: &[KernelArgument],
    ) -> Result<(), SysError> {
        self.cuda
            .launch(self.raw, grid, block, shared_bytes, arguments)
    }
}

pub struct DeviceBuffer<'a> {
    cuda: &'a NvCuda,
    pointer: u64,
    len: usize,
}

impl<'a> DeviceBuffer<'a> {
    pub fn new(cuda: &'a NvCuda, len: usize) -> Result<Self, SysError> {
        let pointer = cuda.alloc(len)?;
        Ok(Self { cuda, pointer, len })
    }

    pub fn from_bytes(cuda: &'a NvCuda, bytes: &[u8]) -> Result<Self, SysError> {
        let buffer = Self::new(cuda, bytes.len())?;
        buffer.write(bytes)?;
        Ok(buffer)
    }

    pub fn pointer(&self) -> u64 {
        self.pointer
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn write(&self, bytes: &[u8]) -> Result<(), SysError> {
        if bytes.len() > self.len {
            return Err(SysError::new("cuMemcpyHtoD", 22));
        }
        self.cuda.copy_h2d(self.pointer, bytes)
    }

    pub fn read(&self, bytes: &mut [u8]) -> Result<(), SysError> {
        if bytes.len() > self.len {
            return Err(SysError::new("cuMemcpyDtoH", 22));
        }
        self.cuda.copy_d2h(bytes, self.pointer)
    }
}

impl Drop for DeviceBuffer<'_> {
    fn drop(&mut self) {
        let code = self.cuda.free(self.pointer);
        let _ = code;
    }
}

pub struct CudaEvent<'a> {
    cuda: &'a NvCuda,
    raw: *mut c_void,
}

impl<'a> CudaEvent<'a> {
    pub fn new(cuda: &'a NvCuda) -> Result<Self, SysError> {
        let raw = cuda.create_event()?;
        Ok(Self { cuda, raw })
    }

    pub fn record(&self) -> Result<(), SysError> {
        self.cuda.record_event(self.raw)
    }

    pub fn synchronize(&self) -> Result<(), SysError> {
        self.cuda.synchronize_event(self.raw)
    }

    pub fn elapsed_ms(&self, end: &Self) -> Result<f32, SysError> {
        self.cuda.elapsed_time(self.raw, end.raw)
    }
}

impl Drop for CudaEvent<'_> {
    fn drop(&mut self) {
        let code = self.cuda.destroy_event(self.raw);
        let _ = code;
    }
}

#[cfg(test)]
mod tests {
    use super::NvCuda;

    #[test]
    fn load_or_report_unavailable() {
        match NvCuda::load() {
            Ok(cuda) => match cuda.first_device() {
                Ok(info) => assert_ne!(info.name, ""),
                Err(error) => assert_eq!(error.operation(), "cuDeviceGetCount"),
            },
            Err(error) => assert_eq!(error.operation(), "nvcuda_load"),
        }
    }
}
