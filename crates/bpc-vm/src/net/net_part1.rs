use super::{Handle, TcpStream, Vm, VmError, port, signed};
pub fn tcp_connect_timeout(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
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
