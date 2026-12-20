use crate::error::CliError;
use bpc_mir::MirProgram;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn ir_text(program: &MirProgram) -> Result<String, CliError> {
    bpc_llvm::emit(program)
        .map_err(|error| CliError::Runtime(format!("llvm backend error: {error}")))
}

pub fn build_llvm(program: &MirProgram, output: &str) -> Result<(), CliError> {
    let ir = ir_text(program)?;
    bpc_llvm::compile_ir(&ir, std::path::Path::new(output))
        .map_err(|error| CliError::Runtime(format!("llvm backend error: {error}")))
}

pub fn run_llvm(program: &MirProgram, output: Option<&str>) -> Result<u8, CliError> {
    let ir = ir_text(program)?;
    let path = temp_exe_path();
    bpc_llvm::compile_ir(&ir, &path)
        .map_err(|error| CliError::Runtime(format!("llvm backend error: {error}")))?;
    if let Some(output) = output
        && let Err(error) = std::fs::copy(&path, output)
    {
        let _ = std::fs::remove_file(&path);
        return Err(CliError::io(format!("cannot write `{output}`: {error}")));
    }
    let status = Command::new(&path).status().map_err(|error| {
        let _ = std::fs::remove_file(&path);
        CliError::io(format!(
            "cannot execute `{}`: {error}",
            path.to_string_lossy()
        ))
    })?;
    let removed = std::fs::remove_file(&path);
    if removed.is_err() {
        return Err(CliError::io("cannot remove temporary image"));
    }
    Ok(u8::try_from(status.code().unwrap_or(1)).unwrap_or(1))
}

fn temp_exe_path() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let extension = if cfg!(windows) { "exe" } else { "elf" };
    let name = format!("bpc_llvm_run_{}_{nanos}.{extension}", std::process::id());
    std::env::temp_dir().join(name)
}
