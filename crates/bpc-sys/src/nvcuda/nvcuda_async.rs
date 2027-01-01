use super::{CUDA_SUCCESS, KernelArgument, NvCuda, SysError, c_void, ptr};
use std::ffi::CString;

fn check(operation: &'static str, code: i32) -> Result<(), SysError> {
    if code == CUDA_SUCCESS {
        Ok(())
    } else {
        Err(SysError::new(operation, code))
    }
}

fn pack_arguments(arguments: &[KernelArgument]) -> Vec<u64> {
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
    storage
}

impl NvCuda {
    pub(crate) fn host_alloc_pinned(&self, len: usize) -> Result<*mut u8, SysError> {
        let mut pointer: *mut c_void = ptr::null_mut();
        let code = unsafe { (self.api.host_alloc)(&raw mut pointer, len.max(1), 0) };
        check("cuMemHostAlloc", code)?;
        Ok(pointer.cast::<u8>())
    }

    pub(crate) fn host_free_pinned(&self, pointer: *mut u8) -> Result<(), SysError> {
        let code = unsafe { (self.api.host_free)(pointer.cast::<c_void>()) };
        check("cuMemFreeHost", code)
    }

    pub(crate) fn stream_create(&self) -> Result<*mut c_void, SysError> {
        let mut stream: *mut c_void = ptr::null_mut();
        let code = unsafe { (self.api.stream_create)(&raw mut stream, 0) };
        check("cuStreamCreate", code)?;
        Ok(stream)
    }

    pub(crate) fn stream_destroy(&self, stream: *mut c_void) -> Result<(), SysError> {
        let code = unsafe { (self.api.stream_destroy)(stream) };
        check("cuStreamDestroy", code)
    }

    pub(crate) fn stream_synchronize(&self, stream: *mut c_void) -> Result<(), SysError> {
        let code = unsafe { (self.api.stream_synchronize)(stream) };
        check("cuStreamSynchronize", code)
    }

    pub(crate) fn copy_h2d_async(
        &self,
        device: u64,
        host: *const u8,
        len: usize,
        stream: *mut c_void,
    ) -> Result<(), SysError> {
        let code =
            unsafe { (self.api.memcpy_h2d_async)(device, host.cast::<c_void>(), len, stream) };
        check("cuMemcpyHtoDAsync", code)
    }

    pub(crate) fn copy_d2h_async(
        &self,
        host: *mut u8,
        device: u64,
        len: usize,
        stream: *mut c_void,
    ) -> Result<(), SysError> {
        let code =
            unsafe { (self.api.memcpy_d2h_async)(host.cast::<c_void>(), device, len, stream) };
        check("cuMemcpyDtoHAsync", code)
    }

    pub(crate) fn hybrid_load_kernel(
        &self,
        image: &[u8],
        entry: &str,
    ) -> Result<(*mut c_void, *mut c_void), SysError> {
        let mut bytes = image.to_vec();
        if !bytes.ends_with(&[0]) {
            bytes.push(0);
        }
        let mut module: *mut c_void = ptr::null_mut();
        let code = unsafe {
            (self.api.module_load_data)(&raw mut module, bytes.as_ptr().cast::<c_void>())
        };
        check("cuModuleLoadData", code)?;
        let name = CString::new(entry).map_err(|_| SysError::new("cuModuleGetFunction", 22))?;
        let mut function: *mut c_void = ptr::null_mut();
        let code =
            unsafe { (self.api.module_get_function)(&raw mut function, module, name.as_ptr()) };
        if let Err(error) = check("cuModuleGetFunction", code) {
            let _ = unsafe { (self.api.module_unload)(module) };
            return Err(error);
        }
        Ok((module, function))
    }

    pub(crate) fn unload_module(&self, module: *mut c_void) {
        let _ = unsafe { (self.api.module_unload)(module) };
    }

    pub(crate) fn launch_raw_stream(
        &self,
        function: *mut c_void,
        grid: [u32; 3],
        block: [u32; 3],
        shared_bytes: u32,
        arguments: &[KernelArgument],
        stream: *mut c_void,
    ) -> Result<(), SysError> {
        let mut storage = pack_arguments(arguments);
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
                stream,
                pointers.as_mut_ptr(),
                ptr::null_mut(),
            )
        };
        check("cuLaunchKernel", code)
    }

    pub(crate) fn device_alloc(&self, len: usize) -> Result<u64, SysError> {
        let mut pointer: u64 = 0;
        let code = unsafe { (self.api.mem_alloc)(&raw mut pointer, len.max(1)) };
        check("cuMemAlloc", code)?;
        Ok(pointer)
    }

    pub(crate) fn device_free(&self, pointer: u64) -> Result<(), SysError> {
        let code = unsafe { (self.api.mem_free)(pointer) };
        check("cuMemFree", code)
    }
}
