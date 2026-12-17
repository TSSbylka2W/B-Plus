use crate::error::SysError;
use crate::ffi;
use crate::socket::Socket;

pub struct UdpSocket {
    socket: Socket,
}

impl UdpSocket {
    pub fn bind(port: u16) -> Result<Self, SysError> {
        ffi::ensure_init()?;
        let raw = ffi::create(false)?;
        let socket = Socket::from_raw(raw);
        ffi::bind_fd(raw, port)?;
        Ok(Self { socket })
    }

    pub fn send_to(&self, bytes: &[u8], port: u16) -> Result<usize, SysError> {
        ffi::send_to(self.socket.raw(), bytes, port)
    }

    pub fn recv_from(&self, out: &mut [u8]) -> Result<usize, SysError> {
        ffi::recv_from(self.socket.raw(), out)
    }

    pub fn local_port(&self) -> Result<u16, SysError> {
        ffi::local_port(self.socket.raw())
    }

    pub fn set_nonblocking(&self, enabled: bool) -> Result<(), SysError> {
        ffi::set_nonblocking(self.socket.raw(), enabled)
    }

    pub fn set_timeout(&self, timeout_ms: u32) -> Result<(), SysError> {
        ffi::set_timeout(self.socket.raw(), timeout_ms)
    }

    pub const fn raw(&self) -> usize {
        self.socket.raw()
    }
}
