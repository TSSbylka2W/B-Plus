use crate::abi_common::{bytes, bytes_mut};
use crate::ffi;

fn raw_fd(fd: i64) -> Option<usize> {
    usize::try_from(fd).ok()
}

fn raw_port(port: i64) -> Option<u16> {
    u16::try_from(port).ok()
}

fn raw_timeout(timeout: i64) -> Option<u32> {
    u32::try_from(timeout).ok()
}

fn raw_len(len: i64) -> Option<usize> {
    usize::try_from(len).ok()
}

fn raw_handle(handle: usize) -> i64 {
    i64::try_from(handle).unwrap_or(-1)
}

fn raw_result(result: Result<usize, crate::error::SysError>) -> i64 {
    result.map_or(-1, |value| i64::try_from(value).unwrap_or(-1))
}

fn raw_recv_result(result: Result<usize, crate::error::SysError>) -> i64 {
    match result {
        Ok(value) => i64::try_from(value).unwrap_or(-1),
        Err(error) if error.is_network_timeout() => -2,
        Err(_) => -1,
    }
}

fn raw_ok(result: Result<(), crate::error::SysError>) -> i64 {
    if result.is_ok() { 0 } else { -1 }
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_net_tcp_listen(port: i64) -> i64 {
    let Some(port) = raw_port(port) else {
        return -1;
    };
    if ffi::ensure_init().is_err() {
        return -1;
    }
    let Ok(fd) = ffi::create(true) else {
        return -1;
    };
    if ffi::bind_fd(fd, port).is_err() || ffi::listen_fd(fd).is_err() {
        let _ = ffi::close_fd(fd);
        return -1;
    }
    raw_handle(fd)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_net_tcp_accept(fd: i64) -> i64 {
    let Some(fd) = raw_fd(fd) else {
        return -1;
    };
    ffi::accept_fd(fd).map_or(-1, raw_handle)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_net_tcp_connect(port: i64) -> i64 {
    let Some(port) = raw_port(port) else {
        return -1;
    };
    if ffi::ensure_init().is_err() {
        return -1;
    }
    let Ok(fd) = ffi::create(true) else {
        return -1;
    };
    if ffi::connect_fd(fd, port).is_err() {
        let _ = ffi::close_fd(fd);
        return -1;
    }
    raw_handle(fd)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_net_tcp_connect_timeout(port: i64, timeout: i64) -> i64 {
    let Some(port) = raw_port(port) else {
        return -1;
    };
    let Some(timeout) = raw_timeout(timeout) else {
        return -1;
    };
    if ffi::ensure_init().is_err() {
        return -1;
    }
    let Ok(fd) = ffi::create(true) else {
        return -1;
    };
    if ffi::connect_fd_timeout(fd, port, timeout).is_err() {
        let _ = ffi::close_fd(fd);
        return -1;
    }
    raw_handle(fd)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_net_send(fd: i64, buffer: *const u8, len: i64) -> i64 {
    let Some(fd) = raw_fd(fd) else {
        return -1;
    };
    let Some(len) = raw_len(len) else {
        return -1;
    };
    let Some(data) = bytes(buffer, len) else {
        return -1;
    };
    raw_result(ffi::send_fd(fd, data))
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_net_recv(fd: i64, buffer: *mut u8, len: i64) -> i64 {
    let Some(fd) = raw_fd(fd) else {
        return -1;
    };
    let Some(len) = raw_len(len) else {
        return -1;
    };
    let Some(out) = bytes_mut(buffer, len) else {
        return -1;
    };
    raw_recv_result(ffi::recv_fd(fd, out))
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_net_close(fd: i64) -> i64 {
    let Some(fd) = raw_fd(fd) else {
        return -1;
    };
    raw_ok(ffi::close_fd(fd))
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_net_udp_bind(port: i64) -> i64 {
    let Some(port) = raw_port(port) else {
        return -1;
    };
    if ffi::ensure_init().is_err() {
        return -1;
    }
    let Ok(fd) = ffi::create(false) else {
        return -1;
    };
    if ffi::bind_fd(fd, port).is_err() {
        let _ = ffi::close_fd(fd);
        return -1;
    }
    raw_handle(fd)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_net_local_port(fd: i64) -> i64 {
    let Some(fd) = raw_fd(fd) else {
        return -1;
    };
    ffi::local_port(fd).map_or(-1, i64::from)
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_net_udp_send_to(fd: i64, buffer: *const u8, len: i64, port: i64) -> i64 {
    let Some(fd) = raw_fd(fd) else {
        return -1;
    };
    let Some(len) = raw_len(len) else {
        return -1;
    };
    let Some(port) = raw_port(port) else {
        return -1;
    };
    let Some(data) = bytes(buffer, len) else {
        return -1;
    };
    raw_result(ffi::send_to(fd, data, port))
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_net_udp_recv_from(fd: i64, buffer: *mut u8, len: i64) -> i64 {
    let Some(fd) = raw_fd(fd) else {
        return -1;
    };
    let Some(len) = raw_len(len) else {
        return -1;
    };
    let Some(out) = bytes_mut(buffer, len) else {
        return -1;
    };
    raw_result(ffi::recv_from(fd, out))
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_net_set_nonblocking(fd: i64, enabled: i64) -> i64 {
    let Some(fd) = raw_fd(fd) else {
        return -1;
    };
    raw_ok(ffi::set_nonblocking(fd, enabled != 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_net_set_timeout(fd: i64, timeout: i64) -> i64 {
    let Some(fd) = raw_fd(fd) else {
        return -1;
    };
    let Some(timeout) = raw_timeout(timeout) else {
        return -1;
    };
    raw_ok(ffi::set_timeout(fd, timeout))
}
