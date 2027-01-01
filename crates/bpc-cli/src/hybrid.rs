use crate::error::CliError;
use bpc_mir::MirProgram;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn ir_text(program: &MirProgram, release: bool) -> Result<String, CliError> {
    let mask = if release {
        crate::pipeline_policy::last_loop_protection()
    } else {
        0
    };
    if release {
        bpc_llvm::set_loop_protection(mask);
    }
    bpc_llvm::set_profile_instrument(crate::pipeline_policy::profile_instrument_enabled());
    bpc_llvm::set_profile_hits(crate::pipeline_policy::profile_hits_snapshot());
    let emitted = if release {
        bpc_llvm::emit_release(program)
    } else {
        bpc_llvm::emit(program)
    };
    bpc_llvm::set_profile_hits::<std::collections::hash_map::RandomState>(None);
    bpc_llvm::set_profile_instrument(false);
    if release {
        bpc_llvm::set_loop_protection(0);
    }
    emitted.map_err(|error| CliError::Runtime(format!("llvm backend error: {error}")))
}

pub fn build_llvm(program: &MirProgram, output: &str, release: bool) -> Result<(), CliError> {
    let ir = ir_text(program, release)?;
    compile(&ir, std::path::Path::new(output), release)
        .map_err(|error| CliError::Runtime(format!("llvm backend error: {error}")))
}

fn compile(ir: &str, output: &std::path::Path, release: bool) -> Result<(), bpc_llvm::LlvmError> {
    if release {
        bpc_llvm::compile_ir_release(ir, output)
    } else {
        bpc_llvm::compile_ir(ir, output)
    }
}

pub fn run_llvm(program: &MirProgram, output: Option<&str>, release: bool) -> Result<u8, CliError> {
    let ir = ir_text(program, release)?;
    let path = temp_exe_path();
    compile(&ir, &path, release)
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
