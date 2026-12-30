use super::{DeviceBuffer, NvCuda, SysError, CudaEvent};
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
