use super::*;
use bpc_rt::nvcuda::{CudaEvent, DeviceBuffer, KernelArgument, NvCuda};

pub fn gpu_unavailable(reason: &str) -> Result<u8, CliError> {
    let text = format!("gpu-bench: unavailable ({reason})\n");
    write_stdout(text.as_bytes()).map(|()| 0)
}

pub fn upload_gpu_buffers(cuda: &NvCuda) -> Result<Vec<DeviceBuffer<'_>>, CliError> {
    let mut buffers = Vec::with_capacity(4);
    for id in 0_u64..4 {
        let bytes = token_buffer(id);
        let buffer = DeviceBuffer::from_bytes(cuda, &bytes)
            .map_err(|error| CliError::Runtime(format!("CUDA buffer upload failed: {error}")))?;
        buffers.push(buffer);
    }
    Ok(buffers)
}

pub fn gpu_kernel_arguments(
    buffers: &[DeviceBuffer<'_>],
    output: &DeviceBuffer<'_>,
    scratch: &DeviceBuffer<'_>,
) -> [KernelArgument; 6] {
    [
        KernelArgument::DevicePtr(buffers[0].pointer()),
        KernelArgument::DevicePtr(buffers[1].pointer()),
        KernelArgument::DevicePtr(buffers[2].pointer()),
        KernelArgument::DevicePtr(buffers[3].pointer()),
        KernelArgument::DevicePtr(output.pointer()),
        KernelArgument::DevicePtr(scratch.pointer()),
    ]
}

pub fn measure_gpu_kernel(
    function: &bpc_rt::nvcuda::CudaFunction<'_>,
    cuda: &NvCuda,
    block: [u32; 3],
    arguments: &[KernelArgument; 6],
    runs: usize,
) -> Result<(f64, f64), CliError> {
    let start = CudaEvent::new(cuda)
        .map_err(|error| CliError::Runtime(format!("CUDA event creation failed: {error}")))?;
    let end = CudaEvent::new(cuda)
        .map_err(|error| CliError::Runtime(format!("CUDA event creation failed: {error}")))?;
    let mut minimum_ms = f64::MAX;
    let mut total_ms = 0.0_f64;
    for _ in 0..runs {
        start
            .record()
            .map_err(|error| CliError::Runtime(format!("CUDA event record failed: {error}")))?;
        function
            .launch([1, 1, 1], block, 0, arguments)
            .map_err(|error| CliError::Runtime(format!("CUDA kernel launch failed: {error}")))?;
        end.record()
            .map_err(|error| CliError::Runtime(format!("CUDA event record failed: {error}")))?;
        end.synchronize()
            .map_err(|error| CliError::Runtime(format!("CUDA kernel execution failed: {error}")))?;
        let elapsed =
            f64::from(start.elapsed_ms(&end).map_err(|error| {
                CliError::Runtime(format!("CUDA event timing failed: {error}"))
            })?);
        minimum_ms = minimum_ms.min(elapsed);
        total_ms += elapsed;
    }
    Ok((minimum_ms, total_ms))
}

pub fn format_gpu_report(
    device: &bpc_rt::nvcuda::CudaDeviceInfo,
    target: &str,
    kernel: &str,
    runs: usize,
    minimum_ms: f64,
    average_ms: f64,
    checksum: i64,
) -> Result<u8, CliError> {
    let token_count = f64::from(u32::try_from(TOKEN_COUNT).unwrap_or(1));
    let tokens_per_second = if minimum_ms > 0.0 {
        token_count * 1000.0 / minimum_ms
    } else {
        0.0
    };
    let mut text = String::new();
    let _ = writeln!(
        text,
        "gpu-bench: device NVIDIA {} (compute {}.{}) target {}",
        device.name, device.major, device.minor, target
    );
    let _ = writeln!(
        text,
        "gpu-bench: kernel {kernel} grid 1x1x1 block {TOKEN_COUNT}x1x1 runs {runs}"
    );
    let verdict = if checksum == EXPECTED_CHECKSUM {
        "verified"
    } else {
        "MISMATCH"
    };
    let _ = writeln!(
        text,
        "gpu-bench: checksum {checksum} expected {EXPECTED_CHECKSUM} {verdict}"
    );
    let _ = writeln!(
        text,
        "gpu-bench: min_ms {minimum_ms:.3} avg_ms {average_ms:.3} tokens {TOKEN_COUNT} tok/s {tokens_per_second:.2}"
    );
    write_stdout(text.as_bytes())?;
    if checksum == EXPECTED_CHECKSUM {
        Ok(0)
    } else {
        Err(CliError::Runtime(format!(
            "GPU checksum mismatch: got {checksum}, expected {EXPECTED_CHECKSUM}"
        )))
    }
}

pub fn run_gpu_bench(path: &str, kernel: &str, runs: usize) -> Result<u8, CliError> {
    let cuda = match NvCuda::load() {
        Ok(cuda) => cuda,
        Err(error) => {
            return gpu_unavailable(&format!("cannot load nvcuda driver library: {error}"));
        }
    };
    let device = match cuda.first_device() {
        Ok(device) => device,
        Err(error) => return gpu_unavailable(&format!("no CUDA device: {error}")),
    };
    cuda.activate_device(device.index)
        .map_err(|error| CliError::Runtime(format!("CUDA context error: {error}")))?;
    let program = pipeline::lower_file(path)?;
    let target = format!("sm_{}{}", device.major, device.minor);
    let options = bpc_backend::ptx::PtxOptions::with_sm(&target)
        .map_err(|error| CliError::Runtime(format!("ptx option error: {error}")))?;
    let ptx = bpc_backend::ptx::generate(&program, &options)
        .map_err(|error| CliError::Runtime(format!("ptx generation error: {error}")))?;
    let module = cuda
        .load_module(&ptx)
        .map_err(|error| CliError::Runtime(format!("CUDA module load failed: {error}")))?;
    let function = module.function(kernel).map_err(|error| {
        CliError::Runtime(format!("CUDA kernel `{kernel}` lookup failed: {error}"))
    })?;
    let buffers = upload_gpu_buffers(&cuda)?;
    let output = DeviceBuffer::new(&cuda, OUTPUT_BYTES)
        .map_err(|error| CliError::Runtime(format!("CUDA output allocation failed: {error}")))?;
    let scratch = DeviceBuffer::from_bytes(&cuda, &vec![0_u8; SCRATCH_BYTES])
        .map_err(|error| CliError::Runtime(format!("CUDA scratch upload failed: {error}")))?;
    let arguments = gpu_kernel_arguments(&buffers, &output, &scratch);
    let block = [u32::try_from(TOKEN_COUNT).unwrap_or(1), 1, 1];
    let (minimum_ms, total_ms) = measure_gpu_kernel(&function, &cuda, block, &arguments, runs)?;
    let mut output_bytes = vec![0_u8; OUTPUT_BYTES];
    output
        .read(&mut output_bytes)
        .map_err(|error| CliError::Runtime(format!("CUDA readback failed: {error}")))?;
    let checksum = token_checksum(&output_bytes);
    let run_count = f64::from(u32::try_from(runs).unwrap_or(1));
    format_gpu_report(
        &device,
        &target,
        kernel,
        runs,
        minimum_ms,
        total_ms / run_count,
        checksum,
    )
}

pub fn run_spirv(path: &str, output: Option<&str>, local_size: &str) -> Result<u8, CliError> {
    let program = pipeline::lower_file(path)?;
    let size = parse_local_size(local_size)?;
    let options = bpc_backend::spirv::SpirvOptions::new(size)
        .map_err(|error| CliError::Runtime(error.to_string()))?;
    let bytes = bpc_backend::spirv::generate_bytes(&program, &options)
        .map_err(|error| CliError::Runtime(error.to_string()))?;
    write_output(output, &bytes)
}
