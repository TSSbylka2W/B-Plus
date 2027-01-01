use crate::support::{I64, PTR};
use bpc_hir::BuiltinFunction;

pub fn param_types(kind: BuiltinFunction) -> Vec<&'static str> {
    match kind {
        BuiltinFunction::AvailableParallelism => Vec::new(),
        BuiltinFunction::ParallelBatch => vec![I64, I64, PTR, I64, PTR],
        BuiltinFunction::HybridStart => vec![PTR, I64, PTR, PTR, I64],
        BuiltinFunction::HybridFinish => vec![I64, PTR],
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
        | BuiltinFunction::CheckedAddI64
        | BuiltinFunction::CheckedAddI64Ok
        | BuiltinFunction::CheckedMulI64
        | BuiltinFunction::CheckedMulI64Ok
        | BuiltinFunction::SaturatingAddI64
        | BuiltinFunction::SaturatingMulI64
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
        BuiltinFunction::StrFindByte => vec![PTR, I64, I64],
        BuiltinFunction::TaintSliceChecked => vec![PTR, I64, I64, I64],
        BuiltinFunction::MemSet | BuiltinFunction::MemWriteU8 | BuiltinFunction::MemWriteI64 => {
            vec![PTR, I64, I64]
        }
        _ => crate::runtime_io::param_types(kind),
    }
}
