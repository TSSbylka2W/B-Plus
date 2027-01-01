use bpc_hir::{BuiltinFunction, SYSTEM_BUILTINS};

fn expected_system_builtins() -> [BuiltinFunction; 8] {
    [
        BuiltinFunction::AppendFile,
        BuiltinFunction::MmapOpen,
        BuiltinFunction::MmapClose,
        BuiltinFunction::BspRun,
        BuiltinFunction::AvailableParallelism,
        BuiltinFunction::ParallelBatch,
        BuiltinFunction::HybridStart,
        BuiltinFunction::HybridFinish,
    ]
}

#[test]
fn backend_parity() {
    for kind in expected_system_builtins() {
        assert!(kind.is_system(), "{} must be marked system", kind.name());
        assert!(
            SYSTEM_BUILTINS.contains(&kind),
            "{} missing from SYSTEM_BUILTINS",
            kind.name()
        );
        assert!(
            bpc_vm::implements_builtin(kind),
            "bpc-vm does not implement {}",
            kind.name()
        );
        assert!(
            bpc_backend::implements_builtin(kind),
            "bpc-backend does not implement {}",
            kind.name()
        );
        assert!(
            bpc_llvm::implements_builtin(kind),
            "bpc-llvm does not implement {}",
            kind.name()
        );
    }
    assert_eq!(SYSTEM_BUILTINS.len(), expected_system_builtins().len());
}
