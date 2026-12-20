use crate::error::VmError;
use crate::exec::Vm;
use bpc_hir::BuiltinFunction;
use bpc_sys::{SysError, TcpListener, TcpStream, UdpSocket};
use std::collections::BTreeMap;

enum Handle {
    Listener(TcpListener),
    Stream(TcpStream),
    Udp(UdpSocket),
}

pub struct NetState {
    next: i64,
    sockets: BTreeMap<i64, Handle>,
    timeouts: BTreeMap<i64, u32>,
    pub(crate) rings: BTreeMap<i64, crate::uring::RingState>,
}

impl NetState {
    pub fn new() -> Self {
        Self {
            next: 3,
            sockets: BTreeMap::new(),
            timeouts: BTreeMap::new(),
            rings: BTreeMap::new(),
        }
    }

    pub(crate) fn alloc_id(&mut self) -> i64 {
        let id = self.next;
        self.next = self.next.saturating_add(1);
        id
    }

    fn insert(&mut self, handle: Handle) -> i64 {
        let id = self.alloc_id();
        self.sockets.insert(id, handle);
        id
    }
}

pub fn builtin(vm: &mut Vm<'_>, kind: BuiltinFunction, args: &[u64]) -> Result<u64, VmError> {
    let value = match kind {
        BuiltinFunction::NetTcpListen => tcp_listen(vm, args)?,
        BuiltinFunction::NetTcpAccept => tcp_accept(vm, args)?,
        BuiltinFunction::NetTcpConnect => tcp_connect(vm, args)?,
        BuiltinFunction::NetSend => send(vm, args)?,
        BuiltinFunction::NetRecv => recv(vm, args)?,
        BuiltinFunction::NetClose => close(vm, args)?,
        BuiltinFunction::NetUdpBind => udp_bind(vm, args)?,
        BuiltinFunction::NetLocalPort => local_port(vm, args)?,
        BuiltinFunction::NetUdpSendTo => udp_send_to(vm, args)?,
        BuiltinFunction::NetUdpRecvFrom => udp_recv_from(vm, args)?,
        BuiltinFunction::NetSetNonblocking => set_nonblocking(vm, args)?,
        BuiltinFunction::NetSetTimeout => set_timeout(vm, args)?,
        BuiltinFunction::NetTcpConnectTimeout => tcp_connect_timeout(vm, args)?,
        BuiltinFunction::RawNetOpen
        | BuiltinFunction::RawNetRecv
        | BuiltinFunction::RawNetSend
        | BuiltinFunction::RawNetClose
        | BuiltinFunction::AfXdpOpen
        | BuiltinFunction::AfXdpRecv
        | BuiltinFunction::AfXdpSend
        | BuiltinFunction::AfXdpClose
        | BuiltinFunction::RioOpen
        | BuiltinFunction::RioRecv
        | BuiltinFunction::RioSend
        | BuiltinFunction::RioWait
        | BuiltinFunction::RioClose => -1,
        BuiltinFunction::NetIocpCreate
        | BuiltinFunction::NetIocpAssociate
        | BuiltinFunction::NetIocpRecv
        | BuiltinFunction::NetIocpSend
        | BuiltinFunction::NetIocpWait => {
            return Err(VmError::new(
                "IOCP completion ports are unavailable in the VM",
            ));
        }
        BuiltinFunction::IoUringCreate
        | BuiltinFunction::IoUringRecv
        | BuiltinFunction::IoUringSend
        | BuiltinFunction::IoUringWait
        | BuiltinFunction::IoUringClose => crate::uring::builtin(vm, kind, args)?,
        _ => return Err(VmError::new("non-network builtin reached network runtime")),
    };
    Ok(value.cast_unsigned())
}

fn arg(args: &[u64], index: usize) -> Result<u64, VmError> {
    args.get(index)
        .copied()
        .ok_or_else(|| VmError::new("missing network builtin argument"))
}

fn signed(args: &[u64], index: usize) -> Result<i64, VmError> {
    Ok(arg(args, index)?.cast_signed())
}

fn port(args: &[u64], index: usize) -> Result<Option<u16>, VmError> {
    Ok(u16::try_from(signed(args, index)?).ok())
}

fn length(args: &[u64], index: usize) -> Result<Option<usize>, VmError> {
    Ok(usize::try_from(signed(args, index)?).ok())
}

fn result_i64(result: Result<usize, SysError>) -> i64 {
    result.map_or(-1, |value| i64::try_from(value).unwrap_or(-1))
}

fn tcp_listen(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let Some(port) = port(args, 0)? else {
        return Ok(-1);
    };
    Ok(match TcpListener::bind(port) {
        Ok(listener) => vm.net.insert(Handle::Listener(listener)),
        Err(_) => -1,
    })
}

fn tcp_connect(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let Some(port) = port(args, 0)? else {
        return Ok(-1);
    };
    Ok(match TcpStream::connect(port) {
        Ok(stream) => vm.net.insert(Handle::Stream(stream)),
        Err(_) => -1,
    })
}

fn tcp_accept(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let fd = signed(args, 0)?;
    let timeout = vm.net.timeouts.get(&fd).copied();
    let accepted = match vm.net.sockets.get(&fd) {
        Some(Handle::Listener(listener)) => Some(timeout.map_or_else(
            || listener.accept(),
            |milliseconds| listener.accept_timeout(milliseconds),
        )),
        _ => None,
    };
    Ok(match accepted {
        Some(Ok(stream)) => vm.net.insert(Handle::Stream(stream)),
        _ => -1,
    })
}

fn udp_bind(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let Some(port) = port(args, 0)? else {
        return Ok(-1);
    };
    Ok(match UdpSocket::bind(port) {
        Ok(socket) => vm.net.insert(Handle::Udp(socket)),
        Err(_) => -1,
    })
}

pub fn send(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let fd = signed(args, 0)?;
    let address = arg(args, 1)?;
    let Some(len) = length(args, 2)? else {
        return Ok(-1);
    };
    let bytes = vm.memory.read_bytes(address, len)?;
    let result = match vm.net.sockets.get(&fd) {
        Some(Handle::Stream(stream)) => Some(stream.send(&bytes)),
        _ => None,
    };
    Ok(result.map_or(-1, result_i64))
}

pub fn recv(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let fd = signed(args, 0)?;
    let address = arg(args, 1)?;
    let Some(len) = length(args, 2)? else {
        return Ok(-1);
    };
    let mut buffer = vec![0_u8; len];
    let result = match vm.net.sockets.get(&fd) {
        Some(Handle::Stream(stream)) => Some(stream.recv(&mut buffer)),
        _ => None,
    };
    let Some(Ok(count)) = result else {
        return Ok(-1);
    };
    vm.memory.write_bytes(address, &buffer[..count])?;
    Ok(i64::try_from(count).unwrap_or(-1))
}

fn close(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let fd = signed(args, 0)?;
    vm.net.timeouts.remove(&fd);
    Ok(if vm.net.sockets.remove(&fd).is_some() {
        0
    } else {
        -1
    })
}

fn local_port(vm: &Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let fd = signed(args, 0)?;
    let result = match vm.net.sockets.get(&fd) {
        Some(Handle::Listener(listener)) => Some(listener.local_port()),
        Some(Handle::Stream(stream)) => Some(stream.local_port()),
        Some(Handle::Udp(socket)) => Some(socket.local_port()),
        None => None,
    };
    Ok(result.map_or(-1, |value| value.map_or(-1, i64::from)))
}

fn udp_send_to(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let fd = signed(args, 0)?;
    let address = arg(args, 1)?;
    let Some(len) = length(args, 2)? else {
        return Ok(-1);
    };
    let Some(port) = port(args, 3)? else {
        return Ok(-1);
    };
    let bytes = vm.memory.read_bytes(address, len)?;
    let result = match vm.net.sockets.get(&fd) {
        Some(Handle::Udp(socket)) => Some(socket.send_to(&bytes, port)),
        _ => None,
    };
    Ok(result.map_or(-1, result_i64))
}

fn udp_recv_from(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let fd = signed(args, 0)?;
    let address = arg(args, 1)?;
    let Some(len) = length(args, 2)? else {
        return Ok(-1);
    };
    let mut buffer = vec![0_u8; len];
    let result = match vm.net.sockets.get(&fd) {
        Some(Handle::Udp(socket)) => Some(socket.recv_from(&mut buffer)),
        _ => None,
    };
    let Some(Ok(count)) = result else {
        return Ok(-1);
    };
    vm.memory.write_bytes(address, &buffer[..count])?;
    Ok(i64::try_from(count).unwrap_or(-1))
}

fn set_nonblocking(vm: &Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let fd = signed(args, 0)?;
    let enabled = arg(args, 1)? != 0;
    let result = match vm.net.sockets.get(&fd) {
        Some(Handle::Listener(listener)) => Some(listener.set_nonblocking(enabled)),
        Some(Handle::Stream(stream)) => Some(stream.set_nonblocking(enabled)),
        Some(Handle::Udp(socket)) => Some(socket.set_nonblocking(enabled)),
        None => None,
    };
    Ok(match result {
        Some(Ok(())) => 0,
        _ => -1,
    })
}

fn set_timeout(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let fd = signed(args, 0)?;
    let timeout = signed(args, 1)?;
    if fd < 0 || timeout <= 0 || timeout > 600_000 {
        return Ok(-1);
    }
    let Ok(milliseconds) = u32::try_from(timeout) else {
        return Ok(-1);
    };
    let result = match vm.net.sockets.get(&fd) {
        Some(Handle::Listener(listener)) => listener.set_timeout(milliseconds),
        Some(Handle::Stream(stream)) => stream.set_timeout(milliseconds),
        Some(Handle::Udp(socket)) => socket.set_timeout(milliseconds),
        None => return Ok(-1),
    };
    if result.is_ok() {
        vm.net.timeouts.insert(fd, milliseconds);
        Ok(0)
    } else {
        Ok(-1)
    }
}

fn tcp_connect_timeout(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let Some(port) = port(args, 0)? else {
        return Ok(-1);
    };
    let timeout = signed(args, 1)?;
    if timeout <= 0 || timeout > 600_000 {
        return Ok(-1);
    }
    let Ok(milliseconds) = u32::try_from(timeout) else {
        return Ok(-1);
    };
    Ok(match TcpStream::connect_timeout(port, milliseconds) {
        Ok(stream) => vm.net.insert(Handle::Stream(stream)),
        Err(_) => -1,
    })
}
