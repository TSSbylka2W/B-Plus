use crate::error::LlvmError;
use std::path::Path;
use std::process::Command;

pub fn clang_available() -> bool {
    let probe = Command::new("clang").arg("--version").output();
    matches!(probe, Ok(output) if output.status.success())
}

pub fn compile_ir(ir: &str, output: &Path) -> Result<(), LlvmError> {
    if !clang_available() {
        return Err(LlvmError::new(
            "LLVM backend requires `clang`, but it was not found on PATH",
        ));
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let temporary =
        std::env::temp_dir().join(format!("bpc_llvm_{}_{nanos}.ll", std::process::id()));
    std::fs::write(&temporary, ir)
        .map_err(|error| LlvmError::new(format!("cannot write temporary LLVM IR: {error}")))?;
    let result = Command::new("clang")
        .arg("-O3")
        .arg("-march=native")
        .arg("-x")
        .arg("ir")
        .arg(&temporary)
        .arg("-o")
        .arg(output)
        .output();
    let _ = std::fs::remove_file(&temporary);
    let outcome = result.map_err(|error| LlvmError::new(format!("cannot run `clang`: {error}")))?;
    if !outcome.status.success() {
        let stderr = String::from_utf8_lossy(&outcome.stderr);
        return Err(LlvmError::new(format!(
            "clang failed to compile LLVM IR: {}",
            stderr.trim()
        )));
    }
    Ok(())
}
