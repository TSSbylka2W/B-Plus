use crate::error::LlvmError;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn clang_program() -> Option<PathBuf> {
    if let Some(configured) = std::env::var_os("BPC_CLANG").map(PathBuf::from)
        && probe(&configured)
    {
        return Some(configured);
    }
    let on_path = PathBuf::from(if cfg!(windows) { "clang.exe" } else { "clang" });
    if probe(&on_path) {
        return Some(on_path);
    }
    candidates().into_iter().find(|path| probe(path))
}

fn candidates() -> Vec<PathBuf> {
    if cfg!(windows) {
        return vec![
            PathBuf::from(r"C:\tools\llvm-mingw\bin\clang.exe"),
            PathBuf::from(r"C:\Program Files\LLVM\bin\clang.exe"),
            PathBuf::from(r"C:\Program Files (x86)\LLVM\bin\clang.exe"),
        ];
    }
    vec![
        PathBuf::from("/usr/bin/clang"),
        PathBuf::from("/usr/local/bin/clang"),
    ]
}

fn probe(program: &Path) -> bool {
    matches!(
        Command::new(program).arg("--version").output(),
        Ok(output) if output.status.success()
    )
}

pub fn clang_available() -> bool {
    clang_program().is_some()
}

pub fn compile_ir(ir: &str, output: &Path) -> Result<(), LlvmError> {
    let clang = clang_program().ok_or_else(|| {
        LlvmError::new(
            "LLVM backend requires `clang`, but it was not found on PATH or in standard locations; set BPC_CLANG",
        )
    })?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let temporary =
        std::env::temp_dir().join(format!("bpc_llvm_{}_{nanos}.ll", std::process::id()));
    std::fs::write(&temporary, ir)
        .map_err(|error| LlvmError::new(format!("cannot write temporary LLVM IR: {error}")))?;
    let mut command = Command::new(&clang);
    command.arg("-O3").arg("-march=native");
    if cfg!(target_arch = "x86_64") {
        command
            .arg("-mllvm")
            .arg("-x86-cmov-converter-threshold=20");
    }
    command
        .arg("-x")
        .arg("ir")
        .arg(&temporary)
        .arg("-o")
        .arg(output);
    if cfg!(windows) {
        command.arg("-lsynchronization");
    } else {
        command.arg("-pthread");
    }
    let result = command.output();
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
