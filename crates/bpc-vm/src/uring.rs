use crate::error::VmError;
use crate::exec::Vm;
use bpc_hir::BuiltinFunction;

pub struct RingState {
    pub(crate) completions: usize,
}

const MAX_ENTRIES: i64 = 32_768;
const MAX_LENGTH: i64 = 64 * 1024 * 1024;

pub fn builtin(vm: &mut Vm<'_>, kind: BuiltinFunction, args: &[u64]) -> Result<i64, VmError> {
    match kind {
        BuiltinFunction::IoUringCreate => create(vm, args),
        BuiltinFunction::IoUringRecv | BuiltinFunction::IoUringSend => submit(vm, kind, args),
        BuiltinFunction::IoUringWait => wait(vm, args),
        BuiltinFunction::IoUringClose => close(vm, args),
        _ => Err(VmError::new(
            "non-io_uring builtin reached io_uring runtime",
        )),
    }
}

fn arg(args: &[u64], index: usize) -> Result<i64, VmError> {
    args.get(index)
        .copied()
        .map(u64::cast_signed)
        .ok_or_else(|| VmError::new("missing io_uring builtin argument"))
}

fn create(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let entries = arg(args, 0)?;
    if entries <= 0 || entries > MAX_ENTRIES {
        return Ok(-1);
    }
    let id = vm.net.alloc_id();
    vm.net.rings.insert(id, RingState { completions: 0 });
    Ok(id)
}

fn submit(vm: &mut Vm<'_>, kind: BuiltinFunction, args: &[u64]) -> Result<i64, VmError> {
    let ring = arg(args, 0)?;
    if ring <= 0 || !vm.net.rings.contains_key(&ring) {
        return Ok(-1);
    }
    let fd = arg(args, 1)?;
    if fd < 0 {
        return Ok(-1);
    }
    let address = args.get(2).copied().unwrap_or(0);
    let length = arg(args, 3)?;
    if !(0..=MAX_LENGTH).contains(&length) {
        return Ok(-1);
    }
    let operation = [args[1], address, length.cast_unsigned()];
    if kind == BuiltinFunction::IoUringRecv {
        crate::net::recv(vm, &operation)?;
    } else {
        crate::net::send(vm, &operation)?;
    }
    if let Some(state) = vm.net.rings.get_mut(&ring) {
        state.completions = state.completions.saturating_add(1);
    }
    Ok(0)
}

fn wait(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let ring = arg(args, 0)?;
    let timeout = arg(args, 1)?;
    if ring <= 0 || timeout < 0 {
        return Ok(-1);
    }
    let Some(state) = vm.net.rings.get_mut(&ring) else {
        return Ok(-1);
    };
    if state.completions == 0 {
        return Ok(0);
    }
    state.completions -= 1;
    Ok(1)
}

fn close(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let ring = arg(args, 0)?;
    if ring <= 0 {
        return Ok(-1);
    }
    Ok(if vm.net.rings.remove(&ring).is_some() {
        0
    } else {
        -1
    })
}
