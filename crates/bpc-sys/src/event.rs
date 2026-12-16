use crate::error::SysError;
use crate::ffi;

pub struct EventLoop {
    handle: usize,
}

impl EventLoop {
    pub fn new() -> Result<Self, SysError> {
        ffi::ensure_init()?;
        Ok(Self {
            handle: ffi::event_new()?,
        })
    }

    #[cfg(windows)]
    pub fn post(&self, key: usize) -> Result<(), SysError> {
        ffi::event_post(self.handle, key)
    }

    #[cfg(windows)]
    pub fn wait(&self, timeout_ms: u32) -> Result<Option<usize>, SysError> {
        ffi::event_wait(self.handle, timeout_ms)
    }

    #[cfg(unix)]
    pub fn add(&self, fd: i32, token: u64) -> Result<(), SysError> {
        let fd = usize::try_from(fd).map_err(|_| SysError::new("event", 9))?;
        ffi::event_add(self.handle, fd, token)
    }

    #[cfg(unix)]
    pub fn wait(&self, events: &mut [(u64, u32)], timeout_ms: i32) -> Result<usize, SysError> {
        ffi::event_wait(self.handle, events, timeout_ms)
    }
}

impl Drop for EventLoop {
    fn drop(&mut self) {
        ffi::event_drop(self.handle);
    }
}
