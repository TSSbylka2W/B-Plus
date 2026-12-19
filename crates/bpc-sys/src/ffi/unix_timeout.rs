use super::unix::set_nonblocking;
use crate::error::SysError;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

const SOL_SOCKET: i32 = 1;
const SO_ERROR: i32 = 4;
const SO_RCVTIMEO: i32 = 20;
const SO_SNDTIMEO: i32 = 21;
const EINTR: i32 = 4;
const EAGAIN: i32 = 11;
const EINPROGRESS: i32 = 115;
const ETIMEDOUT: i32 = 110;
const POLLIN: i16 = 1;
const POLLOUT: i16 = 4;
const MAX_TIMEOUT_MS: u32 = 600_000;

#[repr(C)]
struct TimeVal {
    sec: i64,
    usec: i64,
}

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

// SAFETY: declarations match the Linux libc ABI and wrappers pass valid buffers.
unsafe extern "C" {
    #[link_name = "setsockopt"]
    fn raw_setsockopt(fd: i32, level: i32, name: i32, value: *const u8, len: u32) -> i32;
    #[link_name = "getsockopt"]
    fn raw_getsockopt(fd: i32, level: i32, name: i32, value: *mut u8, len: *mut u32) -> i32;
    #[link_name = "poll"]
    fn raw_poll(fds: *mut PollFd, count: u64, timeout: i32) -> i32;
    #[link_name = "connect"]
    fn raw_connect(fd: i32, name: *const u8, len: u32) -> i32;
    #[link_name = "accept"]
    fn raw_accept(fd: i32, addr: *mut u8, len: *mut u32) -> i32;
}

fn error() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

fn descriptor(fd: usize) -> Result<i32, SysError> {
    i32::try_from(fd).map_err(|_| SysError::new("descriptor", 9))
}

fn validate(timeout_ms: u32) -> Result<(), SysError> {
    if timeout_ms == 0 || timeout_ms > MAX_TIMEOUT_MS {
        Err(SysError::new("timeout", 22))
    } else {
        Ok(())
    }
}

fn loopback(port: u16) -> [u8; 16] {
    let mut addr = [0_u8; 16];
    addr[0..2].copy_from_slice(&2_u16.to_ne_bytes());
    addr[2..4].copy_from_slice(&port.to_be_bytes());
    addr[4..8].copy_from_slice(&[127, 0, 0, 1]);
    addr
}

fn remaining_ms(deadline: Instant) -> i32 {
    let remaining = deadline.saturating_duration_since(Instant::now());
    let millis = remaining.as_millis();
    if millis == 0 {
        0
    } else {
        i32::try_from(millis.min(MAX_TIMEOUT_MS as u128)).unwrap_or(1)
    }
}

fn poll_wait(fd: i32, events: i16, deadline: Instant) -> Result<(), SysError> {
    loop {
        let timeout = remaining_ms(deadline);
        if timeout == 0 {
            return Err(SysError::new("poll", ETIMEDOUT));
        }
        let mut slot = PollFd {
            fd,
            events,
            revents: 0,
        };
        // SAFETY: slot is a valid pollfd structure and count is one.
        let ready = unsafe { raw_poll(&raw mut slot, 1, timeout) };
        if ready > 0 {
            return Ok(());
        }
        if ready == 0 {
            return Err(SysError::new("poll", ETIMEDOUT));
        }
        let code = error();
        if code != EINTR {
            return Err(SysError::new("poll", code));
        }
    }
}

pub fn set_timeout(fd: usize, timeout_ms: u32) -> Result<(), SysError> {
    validate(timeout_ms)?;
    let fd = descriptor(fd)?;
    let value = TimeVal {
        sec: i64::from(timeout_ms / 1000),
        usec: i64::from((timeout_ms % 1000) * 1000),
    };
    for name in [SO_RCVTIMEO, SO_SNDTIMEO] {
        // SAFETY: value is a readable timeval and fd is a live descriptor.
        let result = unsafe {
            raw_setsockopt(
                fd,
                SOL_SOCKET,
                name,
                (&raw const value).cast(),
                u32::try_from(std::mem::size_of::<TimeVal>()).unwrap_or(16),
            )
        };
        if result < 0 {
            return Err(SysError::new("setsockopt", error()));
        }
    }
    Ok(())
}

pub fn connect_fd_timeout(fd: usize, port: u16, timeout_ms: u32) -> Result<(), SysError> {
    validate(timeout_ms)?;
    let descriptor = descriptor(fd)?;
    set_nonblocking(fd, true)?;
    let addr = loopback(port);
    // SAFETY: addr is a valid sockaddr_in buffer and descriptor is live.
    let result = unsafe { raw_connect(descriptor, addr.as_ptr(), 16) };
    if result < 0 {
        let code = error();
        if code != EINPROGRESS && code != EINTR {
            set_nonblocking(fd, false)?;
            return Err(SysError::new("connect", code));
        }
    }
    let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
    if let Err(failure) = poll_wait(descriptor, POLLOUT, deadline) {
        set_nonblocking(fd, false)?;
        return Err(failure);
    }
    let mut code: i32 = 0;
    let mut len: u32 = 4;
    // SAFETY: code and len are valid writable buffers for getsockopt.
    let result = unsafe {
        raw_getsockopt(
            descriptor,
            SOL_SOCKET,
            SO_ERROR,
            (&raw mut code).cast(),
            &raw mut len,
        )
    };
    set_nonblocking(fd, false)?;
    if result < 0 {
        return Err(SysError::new("getsockopt", error()));
    }
    if code != 0 {
        return Err(SysError::new("connect", code));
    }
    Ok(())
}

pub fn accept_fd_timeout(fd: usize, timeout_ms: u32) -> Result<usize, SysError> {
    validate(timeout_ms)?;
    let descriptor = descriptor(fd)?;
    set_nonblocking(fd, true)?;
    let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
    loop {
        // SAFETY: descriptor is a live listening descriptor and null pointers are allowed.
        let handle = unsafe { raw_accept(descriptor, null_mut(), null_mut()) };
        if handle >= 0 {
            set_nonblocking(fd, false)?;
            return usize::try_from(handle).map_err(|_| SysError::new("accept", 9));
        }
        let code = error();
        if code != EAGAIN && code != EINTR {
            set_nonblocking(fd, false)?;
            return Err(SysError::new("accept", code));
        }
        if code == EAGAIN
            && let Err(failure) = poll_wait(descriptor, POLLIN, deadline)
        {
            set_nonblocking(fd, false)?;
            return Err(failure);
        }
        if Instant::now() >= deadline {
            set_nonblocking(fd, false)?;
            return Err(SysError::new("accept", ETIMEDOUT));
        }
    }
}
