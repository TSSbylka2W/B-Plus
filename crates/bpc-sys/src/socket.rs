use crate::error::SysError;
use crate::ffi;

pub struct Socket {
    raw: usize,
}

impl Socket {
    pub const fn from_raw(raw: usize) -> Self {
        Self { raw }
    }

    pub const fn raw(&self) -> usize {
        self.raw
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        let _ = ffi::close_fd(self.raw);
    }
}

pub struct TcpListener {
    socket: Socket,
}

impl TcpListener {
    pub fn bind(port: u16) -> Result<Self, SysError> {
        ffi::ensure_init()?;
        let raw = ffi::create(true)?;
        let socket = Socket::from_raw(raw);
        ffi::bind_fd(raw, port)?;
        ffi::listen_fd(raw)?;
        Ok(Self { socket })
    }

    pub fn accept(&self) -> Result<TcpStream, SysError> {
        let raw = ffi::accept_fd(self.socket.raw())?;
        Ok(TcpStream {
            socket: Socket::from_raw(raw),
        })
    }

    pub fn accept_timeout(&self, timeout_ms: u32) -> Result<TcpStream, SysError> {
        let raw = ffi::accept_fd_timeout(self.socket.raw(), timeout_ms)?;
        Ok(TcpStream {
            socket: Socket::from_raw(raw),
        })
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

pub struct TcpStream {
    socket: Socket,
}

impl TcpStream {
    pub fn connect(port: u16) -> Result<Self, SysError> {
        ffi::ensure_init()?;
        let raw = ffi::create(true)?;
        let socket = Socket::from_raw(raw);
        ffi::connect_fd(raw, port)?;
        Ok(Self { socket })
    }

    pub fn connect_timeout(port: u16, timeout_ms: u32) -> Result<Self, SysError> {
        ffi::ensure_init()?;
        let raw = ffi::create(true)?;
        let socket = Socket::from_raw(raw);
        ffi::connect_fd_timeout(raw, port, timeout_ms)?;
        Ok(Self { socket })
    }

    pub fn send(&self, bytes: &[u8]) -> Result<usize, SysError> {
        ffi::send_fd(self.socket.raw(), bytes)
    }

    pub fn recv(&self, out: &mut [u8]) -> Result<usize, SysError> {
        ffi::recv_fd(self.socket.raw(), out)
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
