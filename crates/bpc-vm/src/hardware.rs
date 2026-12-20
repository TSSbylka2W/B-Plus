use crate::error::VmError;
use bpc_hir::BuiltinFunction;

pub fn unavailable(kind: BuiltinFunction) -> VmError {
    let message = match kind {
        BuiltinFunction::Cli
        | BuiltinFunction::Sti
        | BuiltinFunction::Hlt
        | BuiltinFunction::Iretq
        | BuiltinFunction::Inb
        | BuiltinFunction::Outb
        | BuiltinFunction::Lgdt
        | BuiltinFunction::Lidt
        | BuiltinFunction::ReadCr0
        | BuiltinFunction::ReadCr3
        | BuiltinFunction::ReadCr4
        | BuiltinFunction::WriteCr0
        | BuiltinFunction::WriteCr3
        | BuiltinFunction::WriteCr4 => "x86-64 privileged instruction is not available in the VM",
        BuiltinFunction::MmioReadU8
        | BuiltinFunction::MmioReadU16
        | BuiltinFunction::MmioReadU32
        | BuiltinFunction::MmioReadU64
        | BuiltinFunction::MmioWriteU8
        | BuiltinFunction::MmioWriteU16
        | BuiltinFunction::MmioWriteU32
        | BuiltinFunction::MmioWriteU64 => "memory-mapped I/O is not available in the VM",
        _ => "builtin is not available in the VM",
    };
    VmError::new(message)
}
