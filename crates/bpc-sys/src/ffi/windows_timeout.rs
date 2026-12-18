use super::windows::set_nonblocking;
use crate::error::SysError;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

const SOL_SOCKET: i32 = 0xFFFF;
const SO_SNDTIMEO: i32 = 0x1005;
const SO_RCVTIMEO: i32 = 0x1006;
const SO_ERROR: i32 = 0x1007;
const WSAEINTR: i32 = 10004;
const WSAEWOULDBLOCK: i32 = 10035;
const WSAEINPROGRESS: i32 = 10036;
const WSAETIMEDOUT: i32 = 10060;
const MAX_TIMEOUT_MS: u32 = 600_000;
const INVALID_SOCKET: usize = usize::MAX;

#[repr(C)]
struct FdSet {
    count: u32,
    _pad: u32,
    fds: [usize; 64],
}

#[repr(C)]
struct TimeVal {
    sec: i32,
    usec: i32,
}

// SAFETY: declarations match the ws2_32 ABI and wrappers pass valid buffers and handles.
unsafe extern "system" {
    #[link_name = "setsockopt"]
    fn raw_setsockopt(fd: usize, level: i32, name: i32, value: *const u8, len: i32) -> i32;
    #[link_name = "getsockopt"]
    fn raw_getsockopt(fd: usize, level: i32, name: i32, value: *mut u8, len: *mut i32) -> i32;
    #[link_name = "select"]
    fn raw_select(
        nfds: i32,
        read: *mut u8,
        write: *mut u8,
        except: *mut u8,
        timeout: *const u8,
    ) -> i32;
    #[link_name = "connect"]
    fn raw_connect(fd: usize, name: *const u8, len: i32) -> i32;
    #[link_name = "accept"]
    fn raw_accept(fd: usize, addr: *mut u8, len: *mut i32) -> usize;
    #[link_name = "WSAGetLastError"]
    fn raw_error() -> i32;
}

fn error() -> i32 {
    // SAFETY: WSAGetLastError has no arguments and reads only thread-local state.
    unsafe { raw_error() }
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

fn timeout_value(milliseconds: u32) -> TimeVal {
    TimeVal {
        sec: i32::try_from(milliseconds / 1000).unwrap_or(0),
        usec: i32::try_from((milliseconds % 1000) * 1000).unwrap_or(0),
    }
}

fn restore(fd: usize) -> Result<(), SysError> {
    set_nonblocking(fd, false)
}

pub fn set_timeout(fd: usize, timeout_ms: u32) -> Result<(), SysError> {
    validate(timeout_ms)?;
    let value = timeout_ms.to_ne_bytes();
    for name in [SO_RCVTIMEO, SO_SNDTIMEO] {
        // SAFETY: value is a readable 4-byte DWORD buffer and fd is a live socket.
        let result = unsafe { raw_setsockopt(fd, SOL_SOCKET, name, value.as_ptr(), 4) };
        if result != 0 {
            return Err(SysError::new("setsockopt", error()));
        }
    }
    Ok(())
}

pub fn connect_fd_timeout(fd: usize, port: u16, timeout_ms: u32) -> Result<(), SysError> {
    validate(timeout_ms)?;
    set_nonblocking(fd, true)?;
    let addr = loopback(port);
    // SAFETY: addr is a valid 16-byte sockaddr_in buffer and fd is a live socket.
    let result = unsafe { raw_connect(fd, addr.as_ptr(), 16) };
    if result != 0 {
        let code = error();
        if code != WSAEWOULDBLOCK && code != WSAEINPROGRESS {
            restore(fd)?;
            return Err(SysError::new("connect", code));
        }
        let mut set = FdSet {
            count: 1,
            _pad: 0,
            fds: [0; 64],
        };
        set.fds[0] = fd;
        let timeout = timeout_value(timeout_ms);
        // SAFETY: set and timeout are valid writable buffers for the duration of select.
        let ready = unsafe {
            raw_select(
                0,
                null_mut(),
                (&raw mut set).cast(),
                null_mut(),
                (&raw const timeout).cast(),
            )
        };
        if ready == 0 {
            restore(fd)?;
            return Err(SysError::new("connect", WSAETIMEDOUT));
        }
        if ready < 0 {
            let code = error();
            restore(fd)?;
            return Err(SysError::new("connect", code));
        }
    }
    let mut code: i32 = 0;
    let mut len: i32 = 4;
    // SAFETY: code and len are valid writable buffers for getsockopt.
    let result = unsafe {
        raw_getsockopt(
            fd,
            SOL_SOCKET,
            SO_ERROR,
            (&raw mut code).cast(),
            &raw mut len,
        )
    };
    restore(fd)?;
    if result != 0 {
        return Err(SysError::new("getsockopt", error()));
    }
    if code != 0 {
        return Err(SysError::new("connect", code));
    }
    Ok(())
}

pub fn accept_fd_timeout(fd: usize, timeout_ms: u32) -> Result<usize, SysError> {
    validate(timeout_ms)?;
    set_nonblocking(fd, true)?;
    let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
    loop {
        // SAFETY: fd is a live listening socket and null address pointers are allowed.
        let handle = unsafe { raw_accept(fd, null_mut(), null_mut()) };
        if handle != INVALID_SOCKET {
            let accepted = set_nonblocking(handle, false);
            restore(fd)?;
            accepted?;
            return Ok(handle);
        }
        let code = error();
        if code != WSAEWOULDBLOCK {
            restore(fd)?;
            return Err(SysError::new("accept", code));
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            restore(fd)?;
            return Err(SysError::new("accept", WSAETIMEDOUT));
        }
        let micros = i32::try_from(remaining.as_micros()).unwrap_or(i32::MAX);
        let timeout = TimeVal {
            sec: micros / 1_000_000,
            usec: micros % 1_000_000,
        };
        let mut set = FdSet {
            count: 1,
            _pad: 0,
            fds: [0; 64],
        };
        set.fds[0] = fd;
        // SAFETY: set and timeout are valid writable buffers for the duration of select.
        let ready = unsafe {
            raw_select(
                0,
                (&raw mut set).cast(),
                null_mut(),
                null_mut(),
                (&raw const timeout).cast(),
            )
        };
        if ready == 0 {
            restore(fd)?;
            return Err(SysError::new("accept", WSAETIMEDOUT));
        }
        if ready < 0 {
            let code = error();
            if code == WSAEINTR {
                continue;
            }
            restore(fd)?;
            return Err(SysError::new("accept", code));
        }
    }
}
