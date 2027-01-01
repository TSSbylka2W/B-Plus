use super::{
    CStr, CString, CUDA_SUCCESS, CudaDeviceInfo, CudaFunction, CudaModule, DriverApi,
    KernelArgument, NvCuda, SysError, c_int, c_void, load_library, ptr,
};
impl NvCuda {
    pub fn load() -> Result<Self, SysError> {
        let library = load_library().ok_or_else(|| SysError::new("nvcuda_load", 2))?;
        let api = DriverApi::load(library)?;
        Ok(Self {
            library: library as usize,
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
        let code = unsafe { (self.api.init)(0) };
        Self::check("cuInit", code)
    }

    pub fn device_count(&self) -> Result<usize, SysError> {
        let mut count: c_int = 0;
        let code = unsafe { (self.api.device_get_count)(&raw mut count) };
        Self::check("cuDeviceGetCount", code)?;
        usize::try_from(count).map_err(|_| SysError::new("cuDeviceGetCount", 22))
    }

    pub fn device_info(&self, index: i32) -> Result<CudaDeviceInfo, SysError> {
        let mut device: c_int = 0;
        let code = unsafe { (self.api.device_get)(&raw mut device, index) };
        Self::check("cuDeviceGet", code)?;
        let mut name = [0_i8; 256];
        let code = unsafe { (self.api.device_get_name)(name.as_mut_ptr(), 256, device) };
        Self::check("cuDeviceGetName", code)?;
        let name = unsafe { CStr::from_ptr(name.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        let mut major: c_int = 0;
        let mut minor: c_int = 0;
        let code =
            unsafe { (self.api.device_compute_capability)(&raw mut major, &raw mut minor, device) };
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
        let code = unsafe { (self.api.device_primary_ctx_retain)(&raw mut context, device) };
        Self::check("cuDevicePrimaryCtxRetain", code)?;
        let code = unsafe { (self.api.ctx_set_current)(context) };
        Self::check("cuCtxSetCurrent", code)?;
        let previous = self.context.replace(Some((device, context as usize)));
        if let Some((old_device, old_context)) = previous {
            let _ = old_context;
            let code = unsafe { (self.api.device_primary_ctx_release)(old_device) };
            let _ = code;
        }
        Ok(())
    }

    fn release_context(&self) {
        if let Some((device, _context)) = self.context.borrow_mut().take() {
            let code = unsafe { (self.api.device_primary_ctx_release)(device) };
            let _ = code;
        }
    }

    pub fn synchronize(&self) -> Result<(), SysError> {
        let code = unsafe { (self.api.ctx_synchronize)() };
        Self::check("cuCtxSynchronize", code)
    }

    pub fn load_module<'a>(&'a self, image: &str) -> Result<CudaModule<'a>, SysError> {
        let mut bytes = image.as_bytes().to_vec();
        if !bytes.ends_with(&[0]) {
            bytes.push(0);
        }
        let mut module: *mut c_void = ptr::null_mut();
        let code = unsafe {
            (self.api.module_load_data)(&raw mut module, bytes.as_ptr().cast::<c_void>())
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
        let code = unsafe { (self.api.mem_alloc)(&raw mut pointer, len.max(1)) };
        Self::check("cuMemAlloc", code)?;
        Ok(pointer)
    }

    pub fn free(&self, pointer: u64) -> Result<(), SysError> {
        let code = unsafe { (self.api.mem_free)(pointer) };
        Self::check("cuMemFree", code)
    }

    pub fn copy_h2d(&self, destination: u64, bytes: &[u8]) -> Result<(), SysError> {
        let code = unsafe {
            (self.api.memcpy_h2d)(destination, bytes.as_ptr().cast::<c_void>(), bytes.len())
        };
        Self::check("cuMemcpyHtoD", code)
    }

    pub fn copy_d2h(&self, destination: &mut [u8], source: u64) -> Result<(), SysError> {
        let code = unsafe {
            (self.api.memcpy_d2h)(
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
            (self.api.launch_kernel)(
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

    pub(crate) fn create_event(&self) -> Result<*mut c_void, SysError> {
        let mut event: *mut c_void = ptr::null_mut();
        let code = unsafe { (self.api.event_create)(&raw mut event, 0) };
        Self::check("cuEventCreate", code)?;
        Ok(event)
    }

    pub(crate) fn destroy_event(&self, event: *mut c_void) -> Result<(), SysError> {
        let code = unsafe { (self.api.event_destroy)(event) };
        Self::check("cuEventDestroy", code)
    }

    pub(crate) fn record_event(&self, event: *mut c_void) -> Result<(), SysError> {
        let code = unsafe { (self.api.event_record)(event, ptr::null_mut()) };
        Self::check("cuEventRecord", code)
    }

    pub(crate) fn synchronize_event(&self, event: *mut c_void) -> Result<(), SysError> {
        let code = unsafe { (self.api.event_synchronize)(event) };
        Self::check("cuEventSynchronize", code)
    }

    pub(crate) fn elapsed_time(
        &self,
        start: *mut c_void,
        end: *mut c_void,
    ) -> Result<f32, SysError> {
        let mut milliseconds: f32 = 0.0;
        let code = unsafe { (self.api.event_elapsed_time)(&raw mut milliseconds, start, end) };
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

impl<'a> CudaModule<'a> {
    pub fn function(&self, name: &str) -> Result<CudaFunction<'a>, SysError> {
        let text = CString::new(name).map_err(|_| SysError::new("cuModuleGetFunction", 22))?;
        let mut function: *mut c_void = ptr::null_mut();
        let code = unsafe {
            (self.cuda.api.module_get_function)(&raw mut function, self.raw, text.as_ptr())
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
        let code = unsafe { (self.cuda.api.module_unload)(self.raw) };
        let _ = code;
    }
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
