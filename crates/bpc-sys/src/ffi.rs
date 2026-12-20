use crate::error::SysError;

pub const AF_INET: i32 = 2;
pub const SOCK_STREAM: i32 = 1;
pub const SOCK_DGRAM: i32 = 2;
pub const SOCK_RAW: i32 = 3;
pub const IPPROTO_TCP: i32 = 6;
pub const IPPROTO_UDP: i32 = 17;
pub const BACKLOG: i32 = 128;
#[cfg(windows)]
pub const SOCKET_ERROR: i32 = -1;

#[cfg(windows)]
pub fn len_i32(len: usize, operation: &'static str) -> Result<i32, SysError> {
    i32::try_from(len).map_err(|_| SysError::new(operation, 22))
}

pub fn checked_len(value: i32, operation: &'static str) -> Result<usize, SysError> {
    usize::try_from(value).map_err(|_| SysError::new(operation, 22))
}

fn loopback_addr(port: u16) -> [u8; 16] {
    let mut addr = [0_u8; 16];
    addr[0..2].copy_from_slice(&2_u16.to_ne_bytes());
    addr[2..4].copy_from_slice(&port.to_be_bytes());
    addr[4..8].copy_from_slice(&[127, 0, 0, 1]);
    addr
}

fn port_from_addr(addr: &[u8; 16]) -> u16 {
    u16::from_be_bytes([addr[2], addr[3]])
}

#[cfg(unix)]
mod unix;
#[cfg(unix)]
mod unix_timeout;
#[cfg(target_os = "linux")]
mod unix_uring;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
mod windows_timeout;

#[cfg(windows)]
pub use windows::{
    accept_fd, bind_fd, close_fd, connect_fd, create, create_raw, ensure_init, event_drop,
    event_new, event_post, event_wait, listen_fd, local_port, recv_fd, recv_from, send_fd, send_to,
    set_nonblocking,
};
#[cfg(windows)]
pub use windows_timeout::{accept_fd_timeout, connect_fd_timeout, set_timeout};

#[cfg(unix)]
pub use unix::{
    accept_fd, bind_fd, close_fd, connect_fd, create, create_raw, ensure_init, event_add,
    event_drop, event_new, event_wait, listen_fd, local_port, recv_fd, recv_from, send_fd, send_to,
    set_nonblocking,
};
#[cfg(unix)]
pub use unix_timeout::{accept_fd_timeout, connect_fd_timeout, set_timeout};

#[cfg(target_os = "linux")]
pub use unix_uring::{
    RingSetup, uring_close, uring_enter, uring_mmap, uring_munmap, uring_register, uring_setup,
};
