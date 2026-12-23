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
    )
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
        | BuiltinFunction::MemWriteI64 => index == 0,
        BuiltinFunction::Strcmp
        | BuiltinFunction::StrConcat
        | BuiltinFunction::MemConstEq
        | BuiltinFunction::SecretEqCt
        | BuiltinFunction::MemCopy => index == 0 || index == 1,
        BuiltinFunction::MemFindPattern => index == 0 || index == 2,
        _ => false,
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
    )
}

pub fn runtime_name(kind: BuiltinFunction) -> String {
    format!("@bpc_rt_{}", kind.name())
}

pub fn runtime_param_types(kind: BuiltinFunction) -> Vec<&'static str> {
    match kind {
        BuiltinFunction::Print
        | BuiltinFunction::Len
        | BuiltinFunction::Strlen
        | BuiltinFunction::MemFree
        | BuiltinFunction::MemMarkSecret => vec![PTR],
        BuiltinFunction::PrintI64
        | BuiltinFunction::PrintBool
        | BuiltinFunction::I64ToString
        | BuiltinFunction::AbsI64
        | BuiltinFunction::CtzI64
        | BuiltinFunction::MemAlloc
        | BuiltinFunction::MemAllocZeroed
        | BuiltinFunction::PinCurrentThread
        | BuiltinFunction::AfXdpOpen
        | BuiltinFunction::AfXdpClose
        | BuiltinFunction::RioOpen
        | BuiltinFunction::RioWait
        | BuiltinFunction::RioClose
        | BuiltinFunction::Assert
        | BuiltinFunction::ThreadJoin
        | BuiltinFunction::AtomicLoad
        | BuiltinFunction::MutexLock
        | BuiltinFunction::MutexUnlock => vec![I64],
        BuiltinFunction::AfXdpRecv
        | BuiltinFunction::AfXdpSend
        | BuiltinFunction::RioRecv
        | BuiltinFunction::RioSend => vec![I64, I64, I64, I64],
        BuiltinFunction::Strcmp | BuiltinFunction::StrConcat => vec![PTR, PTR],
        BuiltinFunction::MinI64
        | BuiltinFunction::MaxI64
        | BuiltinFunction::ThreadSpawn
        | BuiltinFunction::AtomicStore
        | BuiltinFunction::AtomicAdd
        | BuiltinFunction::MutexRank
        | BuiltinFunction::FutexWake => vec![I64, I64],
        BuiltinFunction::AtomicCas | BuiltinFunction::FutexWait => vec![I64, I64, I64],
        BuiltinFunction::MemChecksum32
        | BuiltinFunction::MemFreeSecret
        | BuiltinFunction::MemReadU8
        | BuiltinFunction::MemReadI64
        | BuiltinFunction::NonceConsume => vec![PTR, I64],
        BuiltinFunction::MemConstEq | BuiltinFunction::SecretEqCt | BuiltinFunction::MemCopy => {
            vec![PTR, PTR, I64]
        }
        BuiltinFunction::MemFindPattern => vec![PTR, I64, PTR, I64],
        BuiltinFunction::TaintSliceChecked => vec![PTR, I64, I64, I64],
        BuiltinFunction::MemSet | BuiltinFunction::MemWriteU8 | BuiltinFunction::MemWriteI64 => {
            vec![PTR, I64, I64]
        }
        _ => Vec::new(),
    }
}

pub fn runtime_return_type(kind: BuiltinFunction) -> &'static str {
    if builtin_returns_ptr(kind) { PTR } else { I64 }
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
