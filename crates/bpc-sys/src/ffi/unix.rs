use super::{
    AF_INET, BACKLOG, IPPROTO_TCP, IPPROTO_UDP, SOCK_DGRAM, SOCK_RAW, SOCK_STREAM, checked_len,
    loopback_addr, port_from_addr,
};
use crate::error::SysError;
use std::ptr::null_mut;

const F_GETFL: i32 = 3;
const F_SETFL: i32 = 4;
const O_NONBLOCK: i32 = 0x800;

// SAFETY: the declarations match the Linux libc ABI and wrappers pass valid buffers and descriptors.
unsafe extern "C" {
    #[link_name = "socket"]
    fn raw_socket(af: i32, ty: i32, protocol: i32) -> i32;
    #[link_name = "bind"]
    fn raw_bind(fd: i32, name: *const u8, len: u32) -> i32;
    #[link_name = "listen"]
    fn raw_listen(fd: i32, backlog: i32) -> i32;
    #[link_name = "accept"]
    fn raw_accept(fd: i32, addr: *mut u8, len: *mut u32) -> i32;
    #[link_name = "connect"]
    fn raw_connect(fd: i32, name: *const u8, len: u32) -> i32;
    #[link_name = "send"]
    fn raw_send(fd: i32, buf: *const u8, len: usize, flags: i32) -> isize;
    #[link_name = "recv"]
    fn raw_recv(fd: i32, buf: *mut u8, len: usize, flags: i32) -> isize;
    #[link_name = "sendto"]
    fn raw_sendto(
        fd: i32,
        buf: *const u8,
        len: usize,
        flags: i32,
        to: *const u8,
        tolen: u32,
    ) -> isize;
    #[link_name = "recvfrom"]
    fn raw_recvfrom(
        fd: i32,
        buf: *mut u8,
        len: usize,
        flags: i32,
        from: *mut u8,
        fromlen: *mut u32,
    ) -> isize;
    #[link_name = "close"]
    fn raw_close(fd: i32) -> i32;
    #[link_name = "fcntl"]
    fn raw_fcntl(fd: i32, cmd: i32, arg: i32) -> i32;
    #[link_name = "getsockname"]
    fn raw_getsockname(fd: i32, name: *mut u8, len: *mut u32) -> i32;
    #[link_name = "epoll_create1"]
    fn raw_epoll_create(flags: i32) -> i32;
    #[link_name = "epoll_ctl"]
    fn raw_epoll_ctl(epfd: i32, op: i32, fd: i32, event: *mut u8) -> i32;
    #[link_name = "epoll_wait"]
    fn raw_epoll_wait(epfd: i32, events: *mut u8, max: i32, timeout: i32) -> i32;
}

fn last_error() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

fn check_zero(result: i32, operation: &'static str) -> Result<(), SysError> {
    if result < 0 {
        Err(SysError::new(operation, last_error()))
    } else {
        Ok(())
    }
}

fn descriptor(fd: usize) -> Result<i32, SysError> {
    i32::try_from(fd).map_err(|_| SysError::new("descriptor", 9))
}

pub fn ensure_init() -> Result<(), SysError> {
    Ok(())
}

pub fn create(stream: bool) -> Result<usize, SysError> {
    let ty = if stream { SOCK_STREAM } else { SOCK_DGRAM };
    let protocol = if stream { IPPROTO_TCP } else { IPPROTO_UDP };
    // SAFETY: socket takes only integer arguments and returns a new descriptor or -1.
    let fd = unsafe { raw_socket(AF_INET, ty, protocol) };
    if fd < 0 {
        Err(SysError::new("socket", last_error()))
    } else {
        checked_len(fd, "socket")
    }
}

pub fn create_raw(protocol: u8) -> Result<usize, SysError> {
    // SAFETY: socket takes only integer arguments and returns a new descriptor or -1.
    let fd = unsafe { raw_socket(AF_INET, SOCK_RAW, i32::from(protocol)) };
    if fd < 0 {
        Err(SysError::new("socket", last_error()))
    } else {
        checked_len(fd, "socket")
    }
}

pub fn bind_fd(fd: usize, port: u16) -> Result<(), SysError> {
    let addr = loopback_addr(port);
    // SAFETY: addr is a valid sockaddr_in buffer and fd is a live descriptor.
    let result = unsafe { raw_bind(descriptor(fd)?, addr.as_ptr(), 16) };
    check_zero(result, "bind")
}

pub fn listen_fd(fd: usize) -> Result<(), SysError> {
    // SAFETY: fd is a live socket descriptor.
    let result = unsafe { raw_listen(descriptor(fd)?, BACKLOG) };
    check_zero(result, "listen")
}

pub fn accept_fd(fd: usize) -> Result<usize, SysError> {
    // SAFETY: fd is a live listening descriptor and null address pointers are allowed.
    let result = unsafe { raw_accept(descriptor(fd)?, null_mut(), null_mut()) };
    if result < 0 {
        Err(SysError::new("accept", last_error()))
    } else {
        checked_len(result, "accept")
    }
}

pub fn connect_fd(fd: usize, port: u16) -> Result<(), SysError> {
    let addr = loopback_addr(port);
    // SAFETY: addr is a valid sockaddr_in buffer and fd is a live descriptor.
    let result = unsafe { raw_connect(descriptor(fd)?, addr.as_ptr(), 16) };
    check_zero(result, "connect")
}

pub fn send_fd(fd: usize, bytes: &[u8]) -> Result<usize, SysError> {
    // SAFETY: bytes is valid for its length and fd is a live descriptor.
    let result = unsafe { raw_send(descriptor(fd)?, bytes.as_ptr(), bytes.len(), 0) };
    if result < 0 {
        Err(SysError::new("send", last_error()))
    } else {
        usize::try_from(result).map_err(|_| SysError::new("send", 22))
    }
}

pub fn recv_fd(fd: usize, out: &mut [u8]) -> Result<usize, SysError> {
    // SAFETY: out is writable for its length and fd is a live descriptor.
    let result = unsafe { raw_recv(descriptor(fd)?, out.as_mut_ptr(), out.len(), 0) };
    if result < 0 {
        Err(SysError::new("recv", last_error()))
    } else {
        usize::try_from(result).map_err(|_| SysError::new("recv", 22))
    }
}

pub fn send_to(fd: usize, bytes: &[u8], port: u16) -> Result<usize, SysError> {
    let addr = loopback_addr(port);
    // SAFETY: bytes and addr are valid buffers and fd is a live descriptor.
    let result = unsafe {
        raw_sendto(
            descriptor(fd)?,
            bytes.as_ptr(),
            bytes.len(),
            0,
            addr.as_ptr(),
            16,
        )
    };
    if result < 0 {
        Err(SysError::new("sendto", last_error()))
    } else {
        usize::try_from(result).map_err(|_| SysError::new("sendto", 22))
    }
}

pub fn recv_from(fd: usize, out: &mut [u8]) -> Result<usize, SysError> {
    // SAFETY: out is writable and null sender pointers are permitted.
    let result = unsafe {
        raw_recvfrom(
            descriptor(fd)?,
            out.as_mut_ptr(),
            out.len(),
            0,
            null_mut(),
            null_mut(),
        )
    };
    if result < 0 {
        Err(SysError::new("recvfrom", last_error()))
    } else {
        usize::try_from(result).map_err(|_| SysError::new("recvfrom", 22))
    }
}

pub fn close_fd(fd: usize) -> Result<(), SysError> {
    // SAFETY: fd is a live descriptor consumed by close.
    let result = unsafe { raw_close(descriptor(fd)?) };
    check_zero(result, "close")
}

pub fn local_port(fd: usize) -> Result<u16, SysError> {
    let mut addr = [0_u8; 16];
    let mut len: u32 = 16;
    // SAFETY: addr and len are valid writable buffers for getsockname.
    let result = unsafe { raw_getsockname(descriptor(fd)?, addr.as_mut_ptr(), &raw mut len) };
    check_zero(result, "getsockname")?;
    Ok(port_from_addr(&addr))
}

pub fn set_nonblocking(fd: usize, enabled: bool) -> Result<(), SysError> {
    let fd = descriptor(fd)?;
    // SAFETY: fcntl F_GETFL with no extra argument on a live descriptor.
    let flags = unsafe { raw_fcntl(fd, F_GETFL, 0) };
    if flags < 0 {
        return Err(SysError::new("fcntl", last_error()));
    }
    let next = if enabled {
        flags | O_NONBLOCK
    } else {
        flags & !O_NONBLOCK
    };
    // SAFETY: fcntl F_SETFL on a live descriptor with an integer flags argument.
    let result = unsafe { raw_fcntl(fd, F_SETFL, next) };
    check_zero(result, "fcntl")
}

pub fn event_new() -> Result<usize, SysError> {
    // SAFETY: epoll_create1 with flag zero has no pointer arguments.
    let fd = unsafe { raw_epoll_create(0) };
    if fd < 0 {
        Err(SysError::new("epoll_create1", last_error()))
    } else {
        checked_len(fd, "epoll_create1")
    }
}

pub fn event_add(epfd: usize, fd: usize, token: u64) -> Result<(), SysError> {
    let mut event = [0_u8; 12];
    event[0..4].copy_from_slice(&1_u32.to_ne_bytes());
    event[4..12].copy_from_slice(&token.to_ne_bytes());
    // SAFETY: event is a valid epoll_event buffer and both descriptors are live.
    let result =
        unsafe { raw_epoll_ctl(descriptor(epfd)?, 1, descriptor(fd)?, event.as_mut_ptr()) };
    check_zero(result, "epoll_ctl")
}

pub fn event_wait(epfd: usize, out: &mut [(u64, u32)], timeout_ms: i32) -> Result<usize, SysError> {
    let max = i32::try_from(out.len()).map_err(|_| SysError::new("epoll_wait", 22))?;
    let mut raw = vec![[0_u8; 12]; out.len()];
    // SAFETY: raw is writable for max epoll_event entries and epfd is a live descriptor.
    let count =
        unsafe { raw_epoll_wait(descriptor(epfd)?, raw.as_mut_ptr().cast(), max, timeout_ms) };
    check_zero(count, "epoll_wait")?;
    let count = usize::try_from(count).map_err(|_| SysError::new("epoll_wait", 22))?;
    for (slot, bytes) in out.iter_mut().zip(raw.iter()).take(count) {
        let token = u64::from_ne_bytes([
            bytes[4], bytes[5], bytes[6], bytes[7], bytes[8], bytes[9], bytes[10], bytes[11],
        ]);
        let events = u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        *slot = (token, events);
    }
    Ok(count)
}

pub fn event_drop(handle: usize) {
    // SAFETY: handle is a live epoll descriptor consumed by close.
    if let Ok(fd) = descriptor(handle) {
        let _ = unsafe { raw_close(fd) };
    }
}
