use crate::error::VmError;
use crate::exec::Vm;
use bpc_hir::BuiltinFunction;

pub fn builtin(vm: &mut Vm<'_>, kind: BuiltinFunction, args: &[u64]) -> Result<u64, VmError> {
    let value = match kind {
        BuiltinFunction::PrintBool => {
            let value = args.first().copied().unwrap_or(0);
            let text: &[u8] = if value == 0 { b"false" } else { b"true" };
            vm.output.extend_from_slice(text);
            vm.output.push(b'\n');
            return Ok(0);
        }
        BuiltinFunction::Strlen => {
            let address = arg(args, 0)?;
            let bytes = vm.memory.c_string(address)?;
            u64::try_from(bytes.len()).unwrap_or(u64::MAX)
        }
        BuiltinFunction::Strcmp => {
            let left = vm.memory.c_string(arg(args, 0)?)?;
            let right = vm.memory.c_string(arg(args, 1)?)?;
            compare_bytes(&left, &right).cast_unsigned()
        }
        BuiltinFunction::AbsI64 => arg(args, 0)?.cast_signed().wrapping_abs().cast_unsigned(),
        BuiltinFunction::MinI64 => arg(args, 0)?
            .cast_signed()
            .min(arg(args, 1)?.cast_signed())
            .cast_unsigned(),
        BuiltinFunction::MaxI64 => arg(args, 0)?
            .cast_signed()
            .max(arg(args, 1)?.cast_signed())
            .cast_unsigned(),
        _ => {
            return Err(VmError::new(
                "non-stdlib builtin reached standard library runtime",
            ));
        }
    };
    Ok(value)
}

fn arg(args: &[u64], index: usize) -> Result<u64, VmError> {
    args.get(index)
        .copied()
        .ok_or_else(|| VmError::new("missing standard library builtin argument"))
}

fn compare_bytes(left: &[u8], right: &[u8]) -> i64 {
    for (a, b) in left.iter().zip(right.iter()) {
        if a < b {
            return -1;
        }
        if a > b {
            return 1;
        }
    }
    match left.len().cmp(&right.len()) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}
