#[cfg(target_os = "linux")]
use crate::error::SysError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventBackend {
    Iocp,
    Epoll,
    IoUring,
}

#[cfg(target_os = "linux")]
pub struct IoUring {
    fd: usize,
}

#[cfg(target_os = "linux")]
impl IoUring {
    pub fn new(entries: u32) -> Result<Self, SysError> {
        crate::ffi::ensure_init()?;
        if entries == 0 {
            return Err(SysError::new("io_uring_setup", 22));
        }
        Ok(Self {
            fd: crate::ffi::uring_setup(entries)?,
        })
    }

    pub const fn raw(&self) -> usize {
        self.fd
    }
}

#[cfg(target_os = "linux")]
impl Drop for IoUring {
    fn drop(&mut self) {
        crate::ffi::uring_close(self.fd);
    }
}

pub fn io_uring_supported() -> bool {
    #[cfg(target_os = "linux")]
    {
        IoUring::new(32).is_ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

pub fn preferred_backend() -> EventBackend {
    #[cfg(windows)]
    {
        EventBackend::Iocp
    }
    #[cfg(target_os = "linux")]
    {
        if io_uring_supported() {
            EventBackend::IoUring
        } else {
            EventBackend::Epoll
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        EventBackend::Epoll
    }
}
