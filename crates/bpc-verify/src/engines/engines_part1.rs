use super::{
    Command, EngineResult, GPU_BUFFER_BYTES, GPU_UNAVAILABLE, MirProgram, ParamKind, gpu_scalar,
    hash_buffers, param_kind, pattern_bytes, temp_path, vm_scalar,
};
use bpc_rt::nvcuda::{CudaModule, DeviceBuffer, KernelArgument};

pub fn cuda_kernel_kinds(kernel: &bpc_mir::MirFunction) -> Result<Vec<ParamKind>, EngineResult> {
    let mut kinds = Vec::with_capacity(kernel.params.len());
    for param in &kernel.params {
        let Some(info) = kernel.vregs.get(param.index()) else {
            return Err(EngineResult::Failed(format!(
                "kernel `{}` has missing vreg metadata",
                kernel.name
            )));
        };
        kinds.push(param_kind(&info.ty));
    }
    Ok(kinds)
}

pub struct CudaCallArguments<'a> {
    gpu: Vec<KernelArgument>,
    buffers: Vec<DeviceBuffer<'a>>,
    vm: Vec<bpc_vm::KernelArgument>,
    initial: Vec<Vec<u8>>,
}

pub fn cuda_call_arguments<'a>(
    cuda: &'a bpc_rt::nvcuda::NvCuda,
    kernel_name: &str,
    kinds: &[ParamKind],
) -> Result<CudaCallArguments<'a>, EngineResult> {
    let buffer_count = kinds
        .iter()
        .filter(|kind| **kind == ParamKind::Pointer)
        .count();
    if buffer_count == 0 {
        return Err(EngineResult::Unavailable(format!(
            "kernel `{kernel_name}` has no pointer parameters for differential readback"
        )));
    }
    let initial_pattern = pattern_bytes(GPU_BUFFER_BYTES);
    let initial = vec![initial_pattern; buffer_count];
    let mut call = CudaCallArguments {
        gpu: Vec::with_capacity(kinds.len()),
        buffers: Vec::with_capacity(buffer_count),
        vm: Vec::with_capacity(kinds.len()),
        initial,
    };
    let mut next_buffer = 0_usize;
    for kind in kinds {
        if *kind == ParamKind::Pointer {
            let data = &call.initial[next_buffer % call.initial.len()];
            let buffer = DeviceBuffer::from_bytes(cuda, data).map_err(|error| {
                EngineResult::Failed(format!("CUDA buffer allocation failed: {error}"))
            })?;
            call.gpu.push(KernelArgument::DevicePtr(buffer.pointer()));
            call.buffers.push(buffer);
            call.vm.push(bpc_vm::KernelArgument::Buffer(next_buffer));
            next_buffer += 1;
        } else {
            call.gpu.push(gpu_scalar(*kind));
            call.vm
                .push(bpc_vm::KernelArgument::Scalar(vm_scalar(*kind)));
        }
    }
    Ok(call)
}

pub fn launch_and_read_cuda(
    program: &MirProgram,
    cuda: &bpc_rt::nvcuda::NvCuda,
    module: &CudaModule<'_>,
    kernel: &bpc_mir::MirFunction,
    kinds: &[ParamKind],
) -> Result<(Vec<Vec<u8>>, bpc_vm::KernelOutcome), EngineResult> {
    let call = cuda_call_arguments(cuda, &kernel.name, kinds)?;
    let reference = bpc_vm::run_kernel_reference(program, &kernel.name, &call.vm, &call.initial)
        .map_err(|error| {
            EngineResult::Failed(format!(
                "CPU reference execution failed for `{}`: {error}",
                kernel.name
            ))
        })?;
    let function = module.function(&kernel.name).map_err(|error| {
        EngineResult::Failed(format!(
            "CUDA function lookup failed for `{}`: {error}",
            kernel.name
        ))
    })?;
    function
        .launch([1, 1, 1], [1, 1, 1], 0, &call.gpu)
        .map_err(|error| {
            EngineResult::Failed(format!(
                "CUDA kernel launch failed for `{}`: {error}",
                kernel.name
            ))
        })?;
    cuda.synchronize().map_err(|error| {
        EngineResult::Failed(format!(
            "CUDA kernel execution failed for `{}`: {error}",
            kernel.name
        ))
    })?;
    let mut outputs = Vec::with_capacity(call.buffers.len());
    for (buffer, original) in call.buffers.iter().zip(call.initial.iter()) {
        let mut bytes = vec![0_u8; original.len()];
        buffer.read(&mut bytes).map_err(|error| {
            EngineResult::Failed(format!(
                "CUDA readback failed for `{}`: {error}",
                kernel.name
            ))
        })?;
        outputs.push(bytes);
    }
    Ok((outputs, reference))
}

pub fn verify_cuda_kernel(
    program: &MirProgram,
    cuda: &bpc_rt::nvcuda::NvCuda,
    module: &CudaModule<'_>,
    kernel: &bpc_mir::MirFunction,
) -> Result<String, EngineResult> {
    let kinds = cuda_kernel_kinds(kernel)?;
    let (outputs, reference) = launch_and_read_cuda(program, cuda, module, kernel, &kinds)?;
    let expected_hash = hash_buffers(&kernel.name, &reference.buffers);
    let actual_hash = hash_buffers(&kernel.name, &outputs);
    if actual_hash != expected_hash {
        return Err(EngineResult::Failed(format!(
            "GPU kernel `{}` mismatch: CUDA output hash {actual_hash:016x}, CPU reference hash {expected_hash:016x}",
            kernel.name
        )));
    }
    Ok(format!("{}:{:016x}", kernel.name, actual_hash))
}

pub fn run_cuda_gpu(
    program: &MirProgram,
    cuda: &bpc_rt::nvcuda::NvCuda,
    source: &str,
) -> EngineResult {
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
        match verify_cuda_kernel(program, cuda, &module, kernel) {
            Ok(entry) => {
                summary.push_str(&entry);
                summary.push(' ');
            }
            Err(result) => return result,
        }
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
