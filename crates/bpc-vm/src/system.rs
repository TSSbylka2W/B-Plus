use crate::error::VmError;
use crate::exec::Vm;
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::BTreeMap;

pub fn is_system_builtin(kind: BuiltinFunction) -> bool {
    kind.is_system()
}

pub fn builtin(vm: &mut Vm<'_>, kind: BuiltinFunction, args: &[u64]) -> Result<u64, VmError> {
    let value = match kind {
        BuiltinFunction::AppendFile => append(vm, args)?,
        BuiltinFunction::MmapOpen => mmap_open(vm, args)?,
        BuiltinFunction::MmapClose => mmap_close(vm, args),
        BuiltinFunction::BspRun => bsp_run(vm, args)?,
        BuiltinFunction::AvailableParallelism => available_parallelism(),
        BuiltinFunction::ParallelBatch => parallel_batch(vm, args)?,
        BuiltinFunction::HybridStart => u64::MAX,
        BuiltinFunction::HybridFinish => 0,
        _ => return Err(VmError::new("non-system builtin reached system runtime")),
    };
    Ok(value)
}

fn arg(args: &[u64], index: usize) -> Result<u64, VmError> {
    args.get(index)
        .copied()
        .ok_or_else(|| VmError::new("missing system builtin argument"))
}

fn append(vm: &Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let path = vm.memory.c_string(arg(args, 0)?)?;
    let data = vm.memory.c_string(arg(args, 1)?)?;
    let written = bpc_rt::append_file(&path, &data);
    Ok(i64::from(written).cast_unsigned())
}

fn mmap_open(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let path = vm.memory.c_string(arg(args, 0)?)?;
    let out_len = arg(args, 1)?;
    let Ok(mapped) = bpc_rt::MappedFile::open(&path) else {
        return Ok(0);
    };
    let len = mapped.len();
    let address = vm.memory.alloc_bytes(len);
    vm.memory.write_bytes(address, mapped.as_slice())?;
    let encoded = u64::try_from(len).unwrap_or(0).to_le_bytes();
    vm.memory.write_bytes(out_len, &encoded)?;
    vm.mmaps.insert(address, mapped);
    Ok(address)
}

fn mmap_close(vm: &mut Vm<'_>, args: &[u64]) -> u64 {
    let address = args.first().copied().unwrap_or(0);
    if let Some(mapped) = vm.mmaps.remove(&address) {
        drop(mapped);
    }
    0
}

fn bsp_run(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let workers = usize::try_from(arg(args, 0)?.cast_signed())
        .unwrap_or(0)
        .min(4096);
    let ticks = usize::try_from(arg(args, 1)?.cast_signed())
        .unwrap_or(0)
        .min(4096);
    let context = arg(args, 2)?;
    let step = arg(args, 3)?;
    let Ok(index) = usize::try_from(step) else {
        return Ok(0);
    };
    let id = FunctionId::new(index);
    if !vm.program.functions.iter().any(|entry| entry.id == id) {
        return Ok(0);
    }
    if vm
        .program
        .builtins
        .iter()
        .any(|(builtin, _)| *builtin == id)
    {
        return Ok(0);
    }
    for _ in 0..ticks {
        for worker in 0..workers {
            let worker_value = u64::try_from(worker).unwrap_or(0);
            vm.call(id, &[worker_value, context], None)?;
        }
    }
    Ok(0)
}

fn available_parallelism() -> u64 {
    u64::try_from(std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get))
        .unwrap_or(1)
}

fn parallel_batch(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let count = usize::try_from(arg(args, 0)?.cast_signed()).unwrap_or(0);
    let requested = arg(args, 1)?.cast_signed();
    let workers = if requested <= 0 {
        usize::try_from(available_parallelism()).unwrap_or(1)
    } else {
        usize::try_from(requested).unwrap_or(1)
    }
    .clamp(1, 4096);
    let shared = arg(args, 2)?;
    let scratch_bytes = usize::try_from(arg(args, 3)?.cast_signed()).unwrap_or(0);
    if scratch_bytes < 8 {
        return Ok(0);
    }
    let step = arg(args, 4)?;
    let Ok(index) = usize::try_from(step) else {
        return Ok(0);
    };
    let id = FunctionId::new(index);
    if !vm.program.functions.iter().any(|entry| entry.id == id) {
        return Ok(0);
    }
    if vm
        .program
        .builtins
        .iter()
        .any(|(builtin, _)| *builtin == id)
    {
        return Ok(0);
    }
    let aligned = scratch_bytes
        .checked_add(15)
        .map_or(scratch_bytes, |bytes| bytes & !15);
    let mut scratch = Vec::with_capacity(workers);
    for _ in 0..workers {
        let address = vm.memory.alloc_bytes_aligned(aligned, 16);
        if address == 0 {
            return Ok(0);
        }
        scratch.push(address);
    }
    let mut total = 0_i64;
    for worker in 0..workers {
        let start = count.saturating_mul(worker) / workers;
        let end = count.saturating_mul(worker + 1) / workers;
        let base = scratch.get(worker).copied().unwrap_or(0);
        for item in start..end {
            let encoded = base.to_le_bytes();
            vm.memory.write_bytes(base, &encoded)?;
            let item_value = u64::try_from(item).unwrap_or(0);
            let result = vm.call(id, &[item_value, shared, base], None)?.unwrap_or(0);
            total = total.wrapping_add(result.cast_signed());
        }
    }
    Ok(total.cast_unsigned())
}

pub type MmapTable = BTreeMap<u64, bpc_rt::MappedFile>;
