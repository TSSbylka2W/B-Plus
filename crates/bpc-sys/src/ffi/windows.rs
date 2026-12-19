use super::{
    AF_INET, BACKLOG, IPPROTO_TCP, IPPROTO_UDP, SOCK_DGRAM, SOCK_RAW, SOCK_STREAM, SOCKET_ERROR,
    checked_len, len_i32, loopback_addr, port_from_addr,
};
use crate::error::SysError;
use std::ptr::null_mut;
use std::sync::OnceLock;

const INVALID_HANDLE_VALUE: usize = usize::MAX;
const INVALID_SOCKET: usize = usize::MAX;
const FIONBIO: i32 = -2_147_195_266;
const WAIT_TIMEOUT: i32 = 258;

#[link(name = "ws2_32")]
// SAFETY: the declarations match the ws2_32 ABI and wrappers pass valid buffers and handles.
unsafe extern "system" {
    #[link_name = "WSAStartup"]
    fn raw_wsa_startup(version: u16, data: *mut u8) -> i32;
    #[link_name = "socket"]
    fn raw_socket(af: i32, ty: i32, protocol: i32) -> usize;
    #[link_name = "bind"]
    fn raw_bind(socket: usize, name: *const u8, namelen: i32) -> i32;
    #[link_name = "listen"]
    fn raw_listen(socket: usize, backlog: i32) -> i32;
    #[link_name = "accept"]
    fn raw_accept(socket: usize, addr: *mut u8, addrlen: *mut i32) -> usize;
    #[link_name = "connect"]
    fn raw_connect(socket: usize, name: *const u8, namelen: i32) -> i32;
    #[link_name = "send"]
    fn raw_send(socket: usize, buf: *const u8, len: i32, flags: i32) -> i32;
    #[link_name = "recv"]
    fn raw_recv(socket: usize, buf: *mut u8, len: i32, flags: i32) -> i32;
    #[link_name = "sendto"]
    fn raw_sendto(
        socket: usize,
        buf: *const u8,
        len: i32,
        flags: i32,
        to: *const u8,
        tolen: i32,
    ) -> i32;
    #[link_name = "recvfrom"]
    fn raw_recvfrom(
        socket: usize,
        buf: *mut u8,
        len: i32,
        flags: i32,
        from: *mut u8,
        fromlen: *mut i32,
    ) -> i32;
    #[link_name = "closesocket"]
    fn raw_closesocket(socket: usize) -> i32;
    #[link_name = "ioctlsocket"]
    fn raw_ioctlsocket(socket: usize, cmd: i32, arg: *mut u32) -> i32;
    #[link_name = "getsockname"]
    fn raw_getsockname(socket: usize, name: *mut u8, namelen: *mut i32) -> i32;
    #[link_name = "WSAGetLastError"]
    fn raw_wsa_error() -> i32;
}

#[link(name = "kernel32")]
// SAFETY: the declarations match the kernel32 ABI and wrappers pass valid handles and pointers.
unsafe extern "system" {
    #[link_name = "CreateIoCompletionPort"]
    fn raw_create_port(handle: usize, existing: usize, key: usize, threads: u32) -> usize;
    #[link_name = "PostQueuedCompletionStatus"]
    fn raw_post_port(port: usize, bytes: u32, key: usize, overlapped: *mut u8) -> i32;
    #[link_name = "GetQueuedCompletionStatus"]
    fn raw_get_port(
        port: usize,
        bytes: *mut u32,
        key: *mut usize,
        overlapped: *mut *mut u8,
        timeout: u32,
    ) -> i32;
    #[link_name = "CloseHandle"]
    fn raw_close_handle(handle: usize) -> i32;
    #[link_name = "GetLastError"]
    fn raw_last_error() -> u32;
}

fn wsa_error() -> i32 {
    // SAFETY: WSAGetLastError takes no arguments and only reads thread-local state.
    unsafe { raw_wsa_error() }
}

fn last_error() -> i32 {
    // SAFETY: GetLastError takes no arguments and only reads thread-local state.
    unsafe { raw_last_error().cast_signed() }
}

fn check_int(result: i32, operation: &'static str) -> Result<(), SysError> {
    if result == SOCKET_ERROR {
        Err(SysError::new(operation, wsa_error()))
    } else {
        Ok(())
    }
}

pub fn ensure_init() -> Result<(), SysError> {
    static INIT: OnceLock<Result<(), SysError>> = OnceLock::new();
    *INIT.get_or_init(|| {
        let mut data = [0_u64; 51];
        // SAFETY: data is a 408-byte writable buffer valid for the duration of the call.
        let code = unsafe { raw_wsa_startup(0x0202, data.as_mut_ptr().cast()) };
        if code == 0 {
            Ok(())
        } else {
            Err(SysError::new("WSAStartup", code))
        }
    })
}

pub fn create(stream: bool) -> Result<usize, SysError> {
    let ty = if stream { SOCK_STREAM } else { SOCK_DGRAM };
    let protocol = if stream { IPPROTO_TCP } else { IPPROTO_UDP };
    // SAFETY: socket takes only integer arguments and returns a fresh handle or INVALID_SOCKET.
    let handle = unsafe { raw_socket(AF_INET, ty, protocol) };
    if handle == INVALID_SOCKET {
        Err(SysError::new("socket", wsa_error()))
    } else {
        Ok(handle)
    }
}

pub fn create_raw(protocol: u8) -> Result<usize, SysError> {
    // SAFETY: socket takes only integer arguments and returns a fresh handle or INVALID_SOCKET.
    let handle = unsafe { raw_socket(AF_INET, SOCK_RAW, i32::from(protocol)) };
    if handle == INVALID_SOCKET {
        Err(SysError::new("socket", wsa_error()))
    } else {
        Ok(handle)
    }
}

pub fn bind_fd(fd: usize, port: u16) -> Result<(), SysError> {
    let addr = loopback_addr(port);
    // SAFETY: addr is a valid 16-byte sockaddr_in buffer for the duration of the call.
    let result = unsafe { raw_bind(fd, addr.as_ptr(), 16) };
    check_int(result, "bind")
}

pub fn listen_fd(fd: usize) -> Result<(), SysError> {
    // SAFETY: fd is a live socket handle owned by the caller.
    let result = unsafe { raw_listen(fd, BACKLOG) };
    check_int(result, "listen")
}

pub fn accept_fd(fd: usize) -> Result<usize, SysError> {
    // SAFETY: fd is a live listening socket and null address pointers are allowed.
    let handle = unsafe { raw_accept(fd, null_mut(), null_mut()) };
    if handle == INVALID_SOCKET {
        Err(SysError::new("accept", wsa_error()))
    } else {
        set_nonblocking(handle, false)?;
        Ok(handle)
    }
}

pub fn connect_fd(fd: usize, port: u16) -> Result<(), SysError> {
    let addr = loopback_addr(port);
    // SAFETY: addr is a valid 16-byte sockaddr_in buffer for the duration of the call.
    let result = unsafe { raw_connect(fd, addr.as_ptr(), 16) };
    check_int(result, "connect")
}

pub fn send_fd(fd: usize, bytes: &[u8]) -> Result<usize, SysError> {
    let len = len_i32(bytes.len(), "send")?;
    // SAFETY: bytes is valid for len bytes and fd is a live socket handle.
    let result = unsafe { raw_send(fd, bytes.as_ptr(), len, 0) };
    check_int(result, "send")?;
    checked_len(result, "send")
}

pub fn recv_fd(fd: usize, out: &mut [u8]) -> Result<usize, SysError> {
    let len = len_i32(out.len(), "recv")?;
    // SAFETY: out is valid writable memory for len bytes and fd is a live socket handle.
    let result = unsafe { raw_recv(fd, out.as_mut_ptr(), len, 0) };
    check_int(result, "recv")?;
    checked_len(result, "recv")
}

pub fn send_to(fd: usize, bytes: &[u8], port: u16) -> Result<usize, SysError> {
    let len = len_i32(bytes.len(), "sendto")?;
    let addr = loopback_addr(port);
    // SAFETY: bytes and addr are valid for their lengths and fd is a live socket handle.
    let result = unsafe { raw_sendto(fd, bytes.as_ptr(), len, 0, addr.as_ptr(), 16) };
    check_int(result, "sendto")?;
    checked_len(result, "sendto")
}

pub fn recv_from(fd: usize, out: &mut [u8]) -> Result<usize, SysError> {
    let len = len_i32(out.len(), "recvfrom")?;
    // SAFETY: out is writable for len bytes and null sender pointers are permitted.
    let result = unsafe { raw_recvfrom(fd, out.as_mut_ptr(), len, 0, null_mut(), null_mut()) };
    check_int(result, "recvfrom")?;
    checked_len(result, "recvfrom")
}

pub fn close_fd(fd: usize) -> Result<(), SysError> {
    // SAFETY: fd is a live socket handle consumed by closesocket.
    let result = unsafe { raw_closesocket(fd) };
    check_int(result, "closesocket")
}

pub fn local_port(fd: usize) -> Result<u16, SysError> {
    let mut addr = [0_u8; 16];
    let mut len: i32 = 16;
    // SAFETY: addr and len are valid writable buffers for getsockname.
    let result = unsafe { raw_getsockname(fd, addr.as_mut_ptr(), &raw mut len) };
    check_int(result, "getsockname")?;
    Ok(port_from_addr(&addr))
}

pub fn set_nonblocking(fd: usize, enabled: bool) -> Result<(), SysError> {
    let mut mode = u32::from(enabled);
    // SAFETY: mode is a valid pointer to a u32 expected by FIONBIO.
    let result = unsafe { raw_ioctlsocket(fd, FIONBIO, &raw mut mode) };
    check_int(result, "ioctlsocket")
}

pub fn event_new() -> Result<usize, SysError> {
    // SAFETY: INVALID_HANDLE_VALUE with zero existing handle creates a new completion port.
    let handle = unsafe { raw_create_port(INVALID_HANDLE_VALUE, 0, 0, 0) };
    if handle == 0 {
        Err(SysError::new("CreateIoCompletionPort", last_error()))
    } else {
        Ok(handle)
    }
}

pub fn event_post(handle: usize, key: usize) -> Result<(), SysError> {
    // SAFETY: handle is a live completion port and a null overlapped pointer is allowed.
    let result = unsafe { raw_post_port(handle, 0, key, null_mut()) };
    if result == 0 {
        Err(SysError::new("PostQueuedCompletionStatus", last_error()))
    } else {
        Ok(())
    }
}

pub fn event_wait(handle: usize, timeout_ms: u32) -> Result<Option<usize>, SysError> {
    let mut bytes: u32 = 0;
    let mut key: usize = 0;
    let mut overlapped: *mut u8 = null_mut();
    // SAFETY: all out-pointers are valid and handle is a live completion port.
    let result = unsafe {
        raw_get_port(
            handle,
            &raw mut bytes,
            &raw mut key,
            &raw mut overlapped,
            timeout_ms,
        )
    };
    if result != 0 {
        return Ok(Some(key));
    }
    let code = last_error();
    if code == WAIT_TIMEOUT {
        Ok(None)
    } else {
        Err(SysError::new("GetQueuedCompletionStatus", code))
    }
}

pub fn event_drop(handle: usize) {
    // SAFETY: handle is a live completion port consumed by CloseHandle.
    let _ = unsafe { raw_close_handle(handle) };
}
