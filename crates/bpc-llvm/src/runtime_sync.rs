use crate::context::Module;
use crate::error::LlvmError;
use crate::runtime_mem::finish;
use bpc_hir::BuiltinFunction;

pub fn define(kind: BuiltinFunction, module: &mut Module) -> Result<String, LlvmError> {
    match kind {
        BuiltinFunction::AtomicLoad => Ok(atomic_load()),
        BuiltinFunction::AtomicStore => Ok(atomic_store()),
        BuiltinFunction::AtomicAdd => Ok(atomic_add()),
        BuiltinFunction::AtomicCas => Ok(atomic_cas()),
        BuiltinFunction::AtomicFence => Ok(atomic_fence()),
        BuiltinFunction::CpuPause => Ok(cpu_pause(module)),
        BuiltinFunction::MutexLock => Ok(mutex_lock(module)),
        BuiltinFunction::MutexUnlock => Ok(mutex_unlock()),
        BuiltinFunction::MutexRank => Ok(trivial(kind)),
        BuiltinFunction::FutexWait
        | BuiltinFunction::FutexWake
        | BuiltinFunction::ThreadSpawn
        | BuiltinFunction::ThreadJoin => crate::runtime_thread::define(kind, module),
        _ => Err(LlvmError::new(format!(
            "synchronization runtime cannot define `{}`",
            kind.name()
        ))),
    }
}

fn trivial(kind: BuiltinFunction) -> String {
    finish(kind, vec!["entry:".to_owned(), "  ret i64 0".to_owned()])
}

fn atomic_load() -> String {
    finish(
        BuiltinFunction::AtomicLoad,
        vec![
            "entry:".to_owned(),
            "  %ptr = inttoptr i64 %a0 to ptr".to_owned(),
            "  %value = load atomic i64, ptr %ptr seq_cst, align 8".to_owned(),
            "  ret i64 %value".to_owned(),
        ],
    )
}

fn atomic_store() -> String {
    finish(
        BuiltinFunction::AtomicStore,
        vec![
            "entry:".to_owned(),
            "  %ptr = inttoptr i64 %a0 to ptr".to_owned(),
            "  store atomic i64 %a1, ptr %ptr seq_cst, align 8".to_owned(),
            "  ret i64 %a1".to_owned(),
        ],
    )
}

fn atomic_add() -> String {
    finish(
        BuiltinFunction::AtomicAdd,
        vec![
            "entry:".to_owned(),
            "  %ptr = inttoptr i64 %a0 to ptr".to_owned(),
            "  %previous = atomicrmw add ptr %ptr, i64 %a1 seq_cst".to_owned(),
            "  ret i64 %previous".to_owned(),
        ],
    )
}

fn atomic_cas() -> String {
    finish(
        BuiltinFunction::AtomicCas,
        vec![
            "entry:".to_owned(),
            "  %ptr = inttoptr i64 %a0 to ptr".to_owned(),
            "  %outcome = cmpxchg ptr %ptr, i64 %a1, i64 %a2 seq_cst seq_cst".to_owned(),
            "  %previous = extractvalue { i64, i1 } %outcome, 0".to_owned(),
            "  ret i64 %previous".to_owned(),
        ],
    )
}

fn atomic_fence() -> String {
    finish(
        BuiltinFunction::AtomicFence,
        vec![
            "entry:".to_owned(),
            "  fence seq_cst".to_owned(),
            "  ret i64 0".to_owned(),
        ],
    )
}

fn cpu_pause(module: &mut Module) -> String {
    module.require_intrinsic("llvm.x86.sse2.pause", "declare void @llvm.x86.sse2.pause()");
    finish(
        BuiltinFunction::CpuPause,
        vec![
            "entry:".to_owned(),
            "  call void @llvm.x86.sse2.pause()".to_owned(),
            "  ret i64 0".to_owned(),
        ],
    )
}

fn mutex_lock(module: &mut Module) -> String {
    module.require_intrinsic("llvm.x86.sse2.pause", "declare void @llvm.x86.sse2.pause()");
    finish(
        BuiltinFunction::MutexLock,
        vec![
            "entry:".to_owned(),
            "  %ptr = inttoptr i64 %a0 to ptr".to_owned(),
            "  br label %attempt".to_owned(),
            "attempt:".to_owned(),
            "  %outcome = cmpxchg ptr %ptr, i64 0, i64 1 seq_cst seq_cst".to_owned(),
            "  %acquired = extractvalue { i64, i1 } %outcome, 1".to_owned(),
            "  br i1 %acquired, label %done, label %backoff".to_owned(),
            "backoff:".to_owned(),
            "  call void @llvm.x86.sse2.pause()".to_owned(),
            "  br label %attempt".to_owned(),
            "done:".to_owned(),
            "  ret i64 0".to_owned(),
        ],
    )
}

fn mutex_unlock() -> String {
    finish(
        BuiltinFunction::MutexUnlock,
        vec![
            "entry:".to_owned(),
            "  %ptr = inttoptr i64 %a0 to ptr".to_owned(),
            "  store atomic i64 0, ptr %ptr seq_cst, align 8".to_owned(),
            "  ret i64 0".to_owned(),
        ],
    )
}
