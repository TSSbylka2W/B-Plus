use bpc_mir::MirProgram;
use bpc_typecheck::{IntKind, Ty};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EngineResult {
    Output(Vec<u8>),
    Verified(String),
    Unavailable(String),
    Failed(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EngineInfo {
    pub name: &'static str,
    pub available: bool,
    pub detail: String,
}

pub const GPU_UNAVAILABLE: &str = "no NVIDIA CUDA driver/device available through nvcuda; set BPC_GPU_VALIDATOR to an external validator executable";

const GPU_BUFFER_BYTES: usize = 65_536;

fn probe_cuda() -> Result<String, String> {
    let cuda = bpc_rt::nvcuda::NvCuda::load()
        .map_err(|error| format!("cannot load nvcuda driver library ({error})"))?;
    let device = cuda
        .first_device()
        .map_err(|error| format!("CUDA driver probe failed ({error})"))?;
    Ok(format!(
        "NVIDIA {} via nvcuda driver API (compute {}.{})",
        device.name, device.major, device.minor
    ))
}

pub fn engine_info() -> Vec<EngineInfo> {
    let gpu = match (std::env::var_os("BPC_GPU_VALIDATOR"), probe_cuda()) {
        (Some(validator), _) => EngineInfo {
            name: "gpu",
            available: true,
            detail: format!(
                "external GPU validator `{}`",
                PathBuf::from(validator).to_string_lossy()
            ),
        },
        (None, Ok(detail)) => EngineInfo {
            name: "gpu",
            available: true,
            detail,
        },
        (None, Err(reason)) => EngineInfo {
            name: "gpu",
            available: false,
            detail: format!("{GPU_UNAVAILABLE} ({reason})"),
        },
    };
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

#[cfg(unix)]
fn busy_image(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(26)
}

#[cfg(not(unix))]
fn busy_image(_error: &std::io::Error) -> bool {
    false
}

fn run_image_process(path: &Path) -> std::io::Result<std::process::Output> {
    let mut attempts = 0_u32;
    loop {
        match Command::new(path).output() {
            Ok(output) => return Ok(output),
            Err(error) if busy_image(&error) && attempts < 64 => {
                attempts = attempts.saturating_add(1);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(error) => return Err(error),
        }
    }
}

fn execute_binary(path: &Path) -> EngineResult {
    match run_image_process(path) {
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParamKind {
    Pointer,
    Wide,
    Narrow,
    F32,
    F64,
}

fn param_kind(ty: &Ty) -> ParamKind {
    match ty {
        Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) | Ty::String | Ty::Null => ParamKind::Pointer,
        Ty::F32 => ParamKind::F32,
        Ty::F64 => ParamKind::F64,
        Ty::Int(IntKind::I64 | IntKind::U64 | IntKind::BeU64) => ParamKind::Wide,
        _ => ParamKind::Narrow,
    }
}

fn pattern_bytes(len: usize) -> Vec<u8> {
    let mut state: u32 = 0x1234_5678;
    let mut bytes = Vec::with_capacity(len);
    for _ in 0..len {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        bytes.push(u8::try_from(state >> 24).unwrap_or(0));
    }
    bytes
}

fn hash_bytes(hash: &mut u64, bytes: &[u8]) {
    for byte in bytes {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

fn hash_buffers(name: &str, buffers: &[Vec<u8>]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325;
    hash_bytes(&mut hash, name.as_bytes());
    for bytes in buffers {
        hash_bytes(&mut hash, bytes);
    }
    hash
}

fn vm_scalar(kind: ParamKind) -> u64 {
    match kind {
        ParamKind::F32 => f64::from(1.5_f32).to_bits(),
        ParamKind::F64 => 1.5_f64.to_bits(),
        _ => 4,
    }
}

fn gpu_scalar(kind: ParamKind) -> bpc_rt::nvcuda::KernelArgument {
    use bpc_rt::nvcuda::KernelArgument;
    match kind {
        ParamKind::F32 => KernelArgument::F32(1.5),
        ParamKind::F64 => KernelArgument::F64(1.5),
        ParamKind::Wide => KernelArgument::U64(4),
        _ => KernelArgument::U32(4),
    }
}
mod engines_part1;
pub use self::engines_part1::*;
