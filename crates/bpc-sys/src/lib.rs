mod error;
mod event;
mod ffi;
mod raw;
pub mod simd;
mod socket;
mod udp;
mod uring;

pub use error::SysError;
pub use event::EventLoop;
pub use raw::RawSocket;
pub use socket::{TcpListener, TcpStream};
pub use udp::UdpSocket;
#[cfg(target_os = "linux")]
pub use uring::IoUring;
pub use uring::{EventBackend, io_uring_supported, preferred_backend};

#[cfg(test)]
mod tests;
