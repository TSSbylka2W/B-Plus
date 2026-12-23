mod error;
mod event;
mod ffi;
mod jit;
mod random;
mod raw;
pub mod simd;
mod socket;
mod topology;
mod udp;
mod uring;
#[cfg(target_os = "linux")]
mod uring_ops;

pub use error::SysError;
pub use event::EventLoop;
pub use jit::ExecutablePage;
pub use random::fill_random;
pub use raw::RawSocket;
pub use socket::{TcpListener, TcpStream};
pub use topology::{Topology, detect_topology};
pub use udp::UdpSocket;
pub use uring::{EventBackend, io_uring_supported, preferred_backend};
#[cfg(target_os = "linux")]
pub use uring::{IoUring, IoVec};

#[cfg(test)]
mod tests;
