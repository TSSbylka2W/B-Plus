mod abi_alloc;
mod abi_append;
mod abi_bsp;
mod abi_common;
mod abi_event;
mod abi_file;
mod abi_mmap;
mod abi_net;
mod abi_parallel;
mod abi_profile;
mod abi_runtime;
mod clock;
mod error;
mod event;
mod ffi;
mod hybrid;
mod jit;
pub mod nvcuda;
mod platform;
mod random;
mod raw;
pub mod simd;
mod socket;
mod topology;
mod u4;
mod udp;
mod uring;
#[cfg(target_os = "linux")]
mod uring_ops;

pub use abi_append::append_file;
pub use abi_bsp::run_workers;
pub use abi_mmap::MappedFile;
pub use abi_parallel::available_parallelism;
pub use clock::{local_hour, read_tsc_fenced};
pub use error::SysError;
pub use event::EventLoop;
pub use jit::{ExecutablePage, resolve_export};
pub use random::fill_random;
pub use raw::RawSocket;
pub use socket::{TcpListener, TcpStream};
pub use topology::{Topology, detect_topology};
pub use u4::{pack_u4, sat_add_u4, sat_sub_u4, unpack_u4};
pub use udp::UdpSocket;
pub use uring::{EventBackend, io_uring_supported, preferred_backend};
#[cfg(target_os = "linux")]
pub use uring::{IoUring, IoVec};

#[cfg(test)]
mod tests;
