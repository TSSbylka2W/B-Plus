use bpc_mir::MirProgram;
use bpc_typecheck::{IntKind, Ty};
use std::fmt::Write as _;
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ParamKind {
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

#[allow(clippy::too_many_lines)]
fn run_cuda_gpu(program: &MirProgram, cuda: &bpc_rt::nvcuda::NvCuda, source: &str) -> EngineResult {
    let kernels: Vec<&bpc_mir::MirFunction> = program
        .functions
        .iter()
        .filter(|function| function.neuro_flags.gpu())
        .collect();
    if kernels.is_empty() {
        return EngineResult::Unavailable("no #[gpu] kernels in program".to_owned());
    }
    let device = match cuda.first_device() {
        Ok(device) => device,
        Err(error) => {
            return EngineResult::Unavailable(format!("CUDA device unavailable: {error}"));
        }
    };
    let target = format!("sm_{}{}", device.major, device.minor);
    let options = match bpc_backend::ptx::PtxOptions::with_sm(&target) {
        Ok(options) => options,
        Err(error) => return EngineResult::Failed(format!("ptx option error: {error}")),
    };
    let ptx = match bpc_backend::ptx::generate(program, &options) {
        Ok(ptx) => ptx,
        Err(error) => {
            let detail = format!("ptx generation error: {error}");
            if source.trim().is_empty() {
                return EngineResult::Unavailable(detail);
            }
            return EngineResult::Failed(detail);
        }
    };
    if ptx.contains("%tid.") || ptx.contains("%ctaid.") || ptx.contains("%nctaid.") {
        return EngineResult::Unavailable(
            "kernel uses thread/block index builtins; single-invocation CPU reference cannot model a multi-thread launch".to_owned(),
        );
    }
    if let Err(error) = cuda.activate_device(device.index) {
        return EngineResult::Failed(format!("CUDA context error: {error}"));
    }
    let module = match cuda.load_module(&ptx) {
        Ok(module) => module,
        Err(error) => return EngineResult::Failed(format!("CUDA module load failed: {error}")),
    };
    let mut summary = String::new();
    for kernel in kernels {
        let function = match module.function(&kernel.name) {
            Ok(function) => function,
            Err(error) => {
                return EngineResult::Failed(format!(
                    "CUDA function lookup failed for `{}`: {error}",
                    kernel.name
                ));
            }
        };
        let mut kinds = Vec::with_capacity(kernel.params.len());
        for param in &kernel.params {
            let Some(info) = kernel.vregs.get(param.index()) else {
                return EngineResult::Failed(format!(
                    "kernel `{}` has missing vreg metadata",
                    kernel.name
                ));
            };
            kinds.push(param_kind(&info.ty));
        }
        let buffer_count = kinds
            .iter()
            .filter(|kind| **kind == ParamKind::Pointer)
            .count();
        if buffer_count == 0 {
            return EngineResult::Unavailable(format!(
                "kernel `{}` has no pointer parameters for differential readback",
                kernel.name
            ));
        }
        let initial = pattern_bytes(GPU_BUFFER_BYTES);
        let initial_buffers = vec![initial; buffer_count];
        let mut vm_arguments = Vec::with_capacity(kinds.len());
        let mut gpu_arguments = Vec::with_capacity(kinds.len());
        let mut gpu_buffers = Vec::with_capacity(buffer_count);
        let mut next_buffer = 0_usize;
        for kind in &kinds {
            if *kind == ParamKind::Pointer {
                let data = &initial_buffers[next_buffer % initial_buffers.len()];
                let buffer = match bpc_rt::nvcuda::DeviceBuffer::from_bytes(cuda, data) {
                    Ok(buffer) => buffer,
                    Err(error) => {
                        return EngineResult::Failed(format!(
                            "CUDA buffer allocation failed: {error}"
                        ));
                    }
                };
                gpu_arguments.push(bpc_rt::nvcuda::KernelArgument::DevicePtr(buffer.pointer()));
                gpu_buffers.push(buffer);
                vm_arguments.push(bpc_vm::KernelArgument::Buffer(next_buffer));
                next_buffer += 1;
            } else {
                gpu_arguments.push(gpu_scalar(*kind));
                vm_arguments.push(bpc_vm::KernelArgument::Scalar(vm_scalar(*kind)));
            }
        }
        let reference = match bpc_vm::run_kernel_reference(
            program,
            &kernel.name,
            &vm_arguments,
            &initial_buffers,
        ) {
            Ok(outcome) => outcome,
            Err(error) => {
                return EngineResult::Failed(format!(
                    "CPU reference execution failed for `{}`: {error}",
                    kernel.name
                ));
            }
        };
        let expected_hash = hash_buffers(&kernel.name, &reference.buffers);
        if let Err(error) = function.launch([1, 1, 1], [1, 1, 1], 0, &gpu_arguments) {
            return EngineResult::Failed(format!(
                "CUDA kernel launch failed for `{}`: {error}",
                kernel.name
            ));
        }
        if let Err(error) = cuda.synchronize() {
            return EngineResult::Failed(format!(
                "CUDA kernel execution failed for `{}`: {error}",
                kernel.name
            ));
        }
        let mut outputs = Vec::with_capacity(gpu_buffers.len());
        for (buffer, original) in gpu_buffers.iter().zip(initial_buffers.iter()) {
            let mut bytes = vec![0_u8; original.len()];
            if let Err(error) = buffer.read(&mut bytes) {
                return EngineResult::Failed(format!(
                    "CUDA readback failed for `{}`: {error}",
                    kernel.name
                ));
            }
            outputs.push(bytes);
        }
        let actual_hash = hash_buffers(&kernel.name, &outputs);
        if actual_hash != expected_hash {
            return EngineResult::Failed(format!(
                "GPU kernel `{}` mismatch: CUDA output hash {actual_hash:016x}, CPU reference hash {expected_hash:016x}",
                kernel.name
            ));
        }
        let _ = write!(summary, "{}:{:016x} ", kernel.name, actual_hash);
    }
    EngineResult::Verified(format!(
        "CUDA kernels verified on {}: {}",
        device.name,
        summary.trim()
    ))
}

pub fn run_gpu(source: &str) -> EngineResult {
    if let Some(validator) = std::env::var_os("BPC_GPU_VALIDATOR") {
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
        return result;
    }
    let cuda = match bpc_rt::nvcuda::NvCuda::load() {
        Ok(cuda) => cuda,
        Err(error) => {
            return EngineResult::Unavailable(format!("{GPU_UNAVAILABLE} ({error})"));
        }
    };
    if let Err(error) = cuda.first_device() {
        return EngineResult::Unavailable(format!("no usable NVIDIA CUDA device ({error})"));
    }
    if !source.contains("#[gpu]") && !source.contains("#[ gpu ]") {
        return EngineResult::Unavailable("no #[gpu] kernels in program".to_owned());
    }
    let program = match crate::lower::lower_source(source, "gpu_verify.bplus") {
        Ok(program) => program,
        Err(diagnostics) => {
            return EngineResult::Failed(format!(
                "cannot lower GPU source: {}",
                crate::lower::summarize_diagnostics(&diagnostics)
            ));
        }
    };
    run_cuda_gpu(&program, &cuda, source)
}
