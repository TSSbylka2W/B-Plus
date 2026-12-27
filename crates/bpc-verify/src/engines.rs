use bpc_mir::MirProgram;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EngineResult {
    Output(Vec<u8>),
    Unavailable(String),
    Failed(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EngineInfo {
    pub name: &'static str,
    pub available: bool,
    pub detail: String,
}

pub const GPU_UNAVAILABLE: &str = "physical GPU execution is not implemented in this repository; HLSL generation and the GPU cost model only; set BPC_GPU_VALIDATOR to an external validator executable";

pub fn engine_info() -> Vec<EngineInfo> {
    let gpu = std::env::var_os("BPC_GPU_VALIDATOR").map_or_else(
        || EngineInfo {
            name: "gpu",
            available: false,
            detail: GPU_UNAVAILABLE.to_owned(),
        },
        |validator| EngineInfo {
            name: "gpu",
            available: true,
            detail: format!(
                "external GPU validator `{}`",
                PathBuf::from(validator).to_string_lossy()
            ),
        },
    );
    vec![
        EngineInfo {
            name: "vm",
            available: true,
            detail: "bytecode interpreter".to_owned(),
        },
        EngineInfo {
            name: "native-x64",
            available: true,
            detail: "in-tree PE/ELF code generator".to_owned(),
        },
        EngineInfo {
            name: "llvm",
            available: bpc_llvm::clang_available(),
            detail: if bpc_llvm::clang_available() {
                "LLVM IR through clang".to_owned()
            } else {
                "clang not found; set BPC_CLANG".to_owned()
            },
        },
        gpu,
    ]
}

pub fn normalize_output(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn temp_path(tag: &str, extension: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let name = format!(
        "bpc_verify_{tag}_{}_{id}_{nanos}.{extension}",
        std::process::id()
    );
    std::env::temp_dir().join(name)
}

fn executable_extension() -> &'static str {
    if cfg!(windows) { "exe" } else { "elf" }
}

fn native_image(program: &MirProgram) -> Result<Vec<u8>, bpc_backend::BackendError> {
    if cfg!(windows) {
        bpc_backend::compile_pe(program)
    } else {
        bpc_backend::compile_elf(program)
    }
}

fn execute_binary(path: &Path) -> EngineResult {
    match Command::new(path).output() {
        Ok(output) if output.status.success() => EngineResult::Output(output.stdout),
        Ok(output) => {
            let code = output
                .status
                .code()
                .map_or_else(|| "signal".to_owned(), |value| value.to_string());
            let stderr = String::from_utf8_lossy(&output.stderr);
            EngineResult::Failed(format!("process exited with {code}: {}", stderr.trim()))
        }
        Err(error) => EngineResult::Failed(format!(
            "cannot execute `{}`: {error}",
            path.to_string_lossy()
        )),
    }
}

pub fn run_vm(program: &MirProgram) -> EngineResult {
    match bpc_vm::run_program(program) {
        Ok(output) => EngineResult::Output(output.stdout),
        Err(error) => EngineResult::Failed(format!("vm error: {error}")),
    }
}

pub fn run_native(program: &MirProgram) -> EngineResult {
    let bytes = match native_image(program) {
        Ok(bytes) => bytes,
        Err(error) => {
            return EngineResult::Failed(format!("native backend error: {error}"));
        }
    };
    let path = temp_path("native", executable_extension());
    if let Err(error) = std::fs::write(&path, &bytes) {
        return EngineResult::Failed(format!("cannot write temporary image: {error}"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(metadata) = std::fs::metadata(&path) {
            let mut permissions = metadata.permissions();
            permissions.set_mode(0o755);
            let _ = std::fs::set_permissions(&path, permissions);
        }
    }
    let result = execute_binary(&path);
    let _ = std::fs::remove_file(&path);
    result
}

pub fn run_llvm(program: &MirProgram) -> EngineResult {
    if !bpc_llvm::clang_available() {
        return EngineResult::Unavailable("clang not found; set BPC_CLANG".to_owned());
    }
    let ir = match bpc_llvm::emit(program) {
        Ok(ir) => ir,
        Err(error) => return EngineResult::Failed(format!("llvm emit error: {error}")),
    };
    let path = temp_path("llvm", executable_extension());
    if let Err(error) = bpc_llvm::compile_ir(&ir, &path) {
        let _ = std::fs::remove_file(&path);
        let detail = format!("llvm compile error: {error}");
        if detail.contains("bpc_rt") {
            return EngineResult::Unavailable(detail);
        }
        return EngineResult::Failed(detail);
    }
    let result = execute_binary(&path);
    let _ = std::fs::remove_file(&path);
    result
}

pub fn run_gpu(source: &str) -> EngineResult {
    let Some(validator) = std::env::var_os("BPC_GPU_VALIDATOR") else {
        return EngineResult::Unavailable(GPU_UNAVAILABLE.to_owned());
    };
    let path = temp_path("gpu", "bplus");
    if let Err(error) = std::fs::write(&path, source) {
        return EngineResult::Failed(format!("cannot write temporary source: {error}"));
    }
    let result = match Command::new(&validator).arg(&path).output() {
        Ok(output) if output.status.success() => EngineResult::Output(output.stdout),
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            EngineResult::Failed(format!(
                "gpu validator exited with {:?}: {}",
                output.status.code(),
                stderr.trim()
            ))
        }
        Err(error) => EngineResult::Failed(format!("cannot run GPU validator: {error}")),
    };
    let _ = std::fs::remove_file(&path);
    result
}
