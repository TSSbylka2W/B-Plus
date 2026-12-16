use crate::error::SysError;
use crate::ffi;
use crate::socket::Socket;

pub struct RawSocket {
    socket: Socket,
}

impl RawSocket {
    pub fn new(protocol: u8) -> Result<Self, SysError> {
        ffi::ensure_init()?;
        let raw = ffi::create_raw(protocol)?;
        Ok(Self {
            socket: Socket::from_raw(raw),
        })
    }

    pub fn send_to(&self, bytes: &[u8], port: u16) -> Result<usize, SysError> {
        ffi::send_to(self.socket.raw(), bytes, port)
    }

    pub fn recv_from(&self, out: &mut [u8]) -> Result<usize, SysError> {
        ffi::recv_from(self.socket.raw(), out)
    }

    pub fn set_nonblocking(&self, enabled: bool) -> Result<(), SysError> {
        ffi::set_nonblocking(self.socket.raw(), enabled)
    }

    pub const fn raw(&self) -> usize {
        self.socket.raw()
    }
}
