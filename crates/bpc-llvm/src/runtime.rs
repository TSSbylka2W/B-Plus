use crate::error::LlvmError;
use crate::support::{I64, PTR};
use bpc_hir::BuiltinFunction;

pub fn supported(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::Print
            | BuiltinFunction::PrintI64
            | BuiltinFunction::PrintBool
            | BuiltinFunction::Len
            | BuiltinFunction::Strlen
            | BuiltinFunction::Strcmp
            | BuiltinFunction::StrConcat
            | BuiltinFunction::I64ToString
            | BuiltinFunction::AbsI64
            | BuiltinFunction::CtzI64
            | BuiltinFunction::MinI64
            | BuiltinFunction::MaxI64
            | BuiltinFunction::CheckedAddI64
            | BuiltinFunction::CheckedAddI64Ok
            | BuiltinFunction::CheckedMulI64
            | BuiltinFunction::CheckedMulI64Ok
            | BuiltinFunction::SaturatingAddI64
            | BuiltinFunction::SaturatingMulI64
            | BuiltinFunction::ReadI64
            | BuiltinFunction::ReadLine
            | BuiltinFunction::MemAlloc
            | BuiltinFunction::MemAllocZeroed
            | BuiltinFunction::MemFree
            | BuiltinFunction::MemFreeSecret
            | BuiltinFunction::MemMarkSecret
            | BuiltinFunction::MemConstEq
            | BuiltinFunction::SecretEqCt
            | BuiltinFunction::MemCopy
            | BuiltinFunction::MemSet
            | BuiltinFunction::MemReadU8
            | BuiltinFunction::MemWriteU8
            | BuiltinFunction::MemReadI64
            | BuiltinFunction::MemWriteI64
            | BuiltinFunction::TaintSliceChecked
            | BuiltinFunction::NonceConsume
            | BuiltinFunction::MemFindPattern
            | BuiltinFunction::StrFindByte
            | BuiltinFunction::MemChecksum32
            | BuiltinFunction::PinCurrentThread
            | BuiltinFunction::MonotonicMs
            | BuiltinFunction::AfXdpOpen
            | BuiltinFunction::AfXdpRecv
            | BuiltinFunction::AfXdpSend
            | BuiltinFunction::AfXdpClose
            | BuiltinFunction::RioOpen
            | BuiltinFunction::RioRecv
            | BuiltinFunction::RioSend
            | BuiltinFunction::RioWait
            | BuiltinFunction::RioClose
            | BuiltinFunction::Assert
            | BuiltinFunction::ThreadSpawn
            | BuiltinFunction::ThreadJoin
            | BuiltinFunction::AtomicLoad
            | BuiltinFunction::AtomicStore
            | BuiltinFunction::AtomicAdd
            | BuiltinFunction::AtomicCas
            | BuiltinFunction::AtomicFence
            | BuiltinFunction::MutexLock
            | BuiltinFunction::MutexUnlock
            | BuiltinFunction::MutexRank
            | BuiltinFunction::FutexWait
            | BuiltinFunction::FutexWake
            | BuiltinFunction::CpuPause
            | BuiltinFunction::AppendFile
            | BuiltinFunction::MmapOpen
            | BuiltinFunction::MmapClose
            | BuiltinFunction::BspRun
            | BuiltinFunction::AvailableParallelism
            | BuiltinFunction::ParallelBatch
            | BuiltinFunction::HybridStart
            | BuiltinFunction::HybridFinish
    ) || crate::runtime_io::handles(kind)
}

pub fn builtin_arg_is_ptr(kind: BuiltinFunction, index: usize) -> bool {
    match kind {
        BuiltinFunction::Print
        | BuiltinFunction::Len
        | BuiltinFunction::Strlen
        | BuiltinFunction::MemFree
        | BuiltinFunction::MemFreeSecret
        | BuiltinFunction::MemSet
        | BuiltinFunction::MemMarkSecret
        | BuiltinFunction::TaintSliceChecked
        | BuiltinFunction::NonceConsume
        | BuiltinFunction::MemChecksum32
        | BuiltinFunction::MemReadU8
        | BuiltinFunction::MemReadI64
        | BuiltinFunction::MemWriteU8
        | BuiltinFunction::MemWriteI64
        | BuiltinFunction::StrFindByte => index == 0,
        BuiltinFunction::Strcmp
        | BuiltinFunction::StrConcat
        | BuiltinFunction::MemConstEq
        | BuiltinFunction::SecretEqCt
        | BuiltinFunction::MemCopy => index == 0 || index == 1,
        BuiltinFunction::MemFindPattern => index == 0 || index == 2,
        BuiltinFunction::ParallelBatch => index == 2 || index == 4,
        BuiltinFunction::HybridStart => index == 0 || index == 2 || index == 3,
        BuiltinFunction::HybridFinish => index == 1,
        _ => crate::runtime_io::arg_is_ptr(kind, index),
    }
}

pub fn builtin_returns_ptr(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::MemAlloc
            | BuiltinFunction::MemAllocZeroed
            | BuiltinFunction::ReadLine
            | BuiltinFunction::StrConcat
            | BuiltinFunction::I64ToString
    ) || crate::runtime_io::returns_ptr(kind)
}

pub fn runtime_name(kind: BuiltinFunction) -> String {
    format!("@bpc_rt_{}", kind.name())
}

pub use crate::runtime_params::param_types as runtime_param_types;

pub fn runtime_return_type(kind: BuiltinFunction) -> &'static str {
    match kind {
        BuiltinFunction::MmapOpen => PTR,
        BuiltinFunction::MmapClose | BuiltinFunction::BspRun => crate::support::VOID,
        _ if builtin_returns_ptr(kind) => PTR,
        _ => I64,
    }
}

pub fn implements_builtin(kind: BuiltinFunction) -> bool {
    supported(kind)
}

pub fn define(
    kind: BuiltinFunction,
    module: &mut crate::context::Module,
) -> Result<String, LlvmError> {
    if !supported(kind) {
        return Err(LlvmError::new(format!(
            "LLVM backend does not support builtin `{}`",
            kind.name()
        )));
    }
    if kind.is_system() {
        return Ok(crate::emit_system::declaration(kind).to_owned());
    }
    if crate::runtime_io::handles(kind) {
        return Ok(crate::runtime_io::define(kind, module));
    }
    if is_sync(kind) {
        return crate::runtime_sync::define(kind, module);
    }
    if matches!(
        kind,
        BuiltinFunction::StrConcat | BuiltinFunction::I64ToString
    ) {
        return crate::runtime_string::define(kind, module);
    }
    if is_memory(kind) {
        return crate::runtime_mem::define(kind, module);
    }
    crate::runtime_defs::define(kind, module)
}

fn is_sync(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::ThreadSpawn
            | BuiltinFunction::ThreadJoin
            | BuiltinFunction::AtomicLoad
            | BuiltinFunction::AtomicStore
            | BuiltinFunction::AtomicAdd
            | BuiltinFunction::AtomicCas
            | BuiltinFunction::AtomicFence
            | BuiltinFunction::CpuPause
            | BuiltinFunction::MutexLock
            | BuiltinFunction::MutexUnlock
            | BuiltinFunction::MutexRank
            | BuiltinFunction::FutexWait
            | BuiltinFunction::FutexWake
    )
}

fn is_memory(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::MemAlloc
            | BuiltinFunction::MemAllocZeroed
            | BuiltinFunction::MemFree
            | BuiltinFunction::MemFreeSecret
            | BuiltinFunction::MemMarkSecret
            | BuiltinFunction::MemConstEq
            | BuiltinFunction::MemCopy
            | BuiltinFunction::MemSet
            | BuiltinFunction::MemReadU8
            | BuiltinFunction::MemWriteU8
            | BuiltinFunction::MemReadI64
            | BuiltinFunction::MemWriteI64
            | BuiltinFunction::TaintSliceChecked
            | BuiltinFunction::NonceConsume
            | BuiltinFunction::MemFindPattern
            | BuiltinFunction::StrFindByte
            | BuiltinFunction::MemChecksum32
            | BuiltinFunction::PinCurrentThread
            | BuiltinFunction::MonotonicMs
            | BuiltinFunction::AfXdpOpen
            | BuiltinFunction::AfXdpRecv
            | BuiltinFunction::AfXdpSend
            | BuiltinFunction::AfXdpClose
            | BuiltinFunction::RioOpen
            | BuiltinFunction::RioRecv
            | BuiltinFunction::RioSend
            | BuiltinFunction::RioWait
            | BuiltinFunction::RioClose
    )
}

pub fn header(kind: BuiltinFunction) -> String {
    let params: Vec<String> = runtime_param_types(kind)
        .iter()
        .enumerate()
        .map(|(index, ty)| format!("{ty} %a{index}"))
        .collect();
    let noalias = if builtin_returns_ptr(kind) {
        "align 16 noalias "
    } else {
        ""
    };
    let secret = if crate::secret::is_secret_builtin(kind) {
        " #1"
    } else {
        " #0"
    };
    let attrs = runtime_attrs(kind);
    format!(
        "define fastcc {noalias}{} {}({}){attrs}{secret} {{",
        runtime_return_type(kind),
        runtime_name(kind),
        params.join(", ")
    )
}

fn runtime_attrs(kind: BuiltinFunction) -> &'static str {
    match kind {
        BuiltinFunction::MemReadU8 | BuiltinFunction::MemReadI64 => {
            " alwaysinline memory(argmem: read)"
        }
        BuiltinFunction::MemWriteU8 | BuiltinFunction::MemWriteI64 | BuiltinFunction::MemSet => {
            " alwaysinline memory(argmem: write)"
        }
        BuiltinFunction::MemCopy => " alwaysinline memory(argmem: readwrite)",
        BuiltinFunction::MemAlloc | BuiltinFunction::MemAllocZeroed => " alwaysinline",
        _ => "",
    }
}
