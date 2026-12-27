use crate::args::Command;
use crate::error::CliError;
use crate::native::write_stdout;
use crate::pipeline;
use std::fmt::Write as _;

const TOKEN_COUNT: usize = 100;
const BUFFER_BYTES: usize = 16_384_000;
const OUTPUT_BYTES: usize = TOKEN_COUNT * 4;
const SCRATCH_BYTES: usize = TOKEN_COUNT * 128;
const EXPECTED_CHECKSUM: i64 = 4_097_375_674;

pub fn ptx_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut path: Option<String> = None;
    let mut output: Option<String> = None;
    let mut sm = String::from("sm_120");
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-o" | "--output" => {
                output = Some(
                    iter.next()
                        .ok_or_else(|| "missing value for `-o`".to_owned())?,
                );
            }
            "--sm" => {
                sm = iter
                    .next()
                    .ok_or_else(|| "missing value for `--sm`".to_owned())?;
            }
            other if other.starts_with("--sm=") => {
                other.trim_start_matches("--sm=").clone_into(&mut sm);
            }
            other if other.starts_with('-') => return Err(format!("unknown option `{other}`")),
            other => {
                if path.is_some() {
                    return Err(format!("unexpected argument `{other}`"));
                }
                path = Some(other.to_owned());
            }
        }
    }
    let path = path.ok_or_else(|| "missing source file path".to_owned())?;
    Ok(Command::Ptx { path, output, sm })
}

pub fn spirv_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut path: Option<String> = None;
    let mut output: Option<String> = None;
    let mut local_size = String::from("64,1,1");
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-o" | "--output" => {
                output = Some(
                    iter.next()
                        .ok_or_else(|| "missing value for `-o`".to_owned())?,
                );
            }
            "--local-size" => {
                local_size = iter
                    .next()
                    .ok_or_else(|| "missing value for `--local-size`".to_owned())?;
            }
            other if other.starts_with("--local-size=") => {
                other
                    .trim_start_matches("--local-size=")
                    .clone_into(&mut local_size);
            }
            other if other.starts_with('-') => return Err(format!("unknown option `{other}`")),
            other => {
                if path.is_some() {
                    return Err(format!("unexpected argument `{other}`"));
                }
                path = Some(other.to_owned());
            }
        }
    }
    let path = path.ok_or_else(|| "missing source file path".to_owned())?;
    Ok(Command::Spirv {
        path,
        output,
        local_size,
    })
}

fn parse_local_size(text: &str) -> Result<[u32; 3], CliError> {
    let parts: Vec<&str> = text
        .split([',', 'x', 'X'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() != 3 {
        return Err(CliError::usage(format!(
            "invalid local size `{text}` (expected X,Y,Z)"
        )));
    }
    let mut size = [1u32; 3];
    for (slot, part) in size.iter_mut().zip(parts) {
        *slot = part
            .parse::<u32>()
            .map_err(|_| CliError::usage(format!("invalid local size `{text}`")))?;
    }
    Ok(size)
}

fn write_output(output: Option<&str>, bytes: &[u8]) -> Result<u8, CliError> {
    output.map_or_else(
        || crate::native::write_stdout(bytes).map(|()| 0),
        |path| {
            std::fs::write(path, bytes)
                .map_err(|error| CliError::io(format!("cannot write `{path}`: {error}")))
                .map(|()| 0)
        },
    )
}

pub fn run_ptx(path: &str, output: Option<&str>, sm: &str) -> Result<u8, CliError> {
    let program = pipeline::lower_file(path)?;
    let options = bpc_backend::ptx::PtxOptions::with_sm(sm)
        .map_err(|error| CliError::Runtime(error.to_string()))?;
    let text = bpc_backend::ptx::generate(&program, &options)
        .map_err(|error| CliError::Runtime(error.to_string()))?;
    write_output(output, text.as_bytes())
}

pub fn gpu_bench_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut path: Option<String> = None;
    let mut kernel = String::from("run_token_kernel");
    let mut runs = 10_usize;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--kernel" => {
                kernel = iter
                    .next()
                    .ok_or_else(|| "missing value for `--kernel`".to_owned())?;
            }
            "--runs" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `--runs`".to_owned())?;
                runs = value
                    .parse::<usize>()
                    .map_err(|_| format!("invalid run count `{value}`"))?;
                if runs == 0 {
                    return Err("run count must be positive".to_owned());
                }
            }
            other if other.starts_with('-') => return Err(format!("unknown option `{other}`")),
            other => {
                if path.is_some() {
                    return Err(format!("unexpected argument `{other}`"));
                }
                path = Some(other.to_owned());
            }
        }
    }
    let path = path.ok_or_else(|| "missing source file path".to_owned())?;
    Ok(Command::GpuBench { path, kernel, runs })
}

fn token_buffer(buffer_id: u64) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(BUFFER_BYTES);
    for block in 0_u64..256_000 {
        let gid = buffer_id * 256_000 + block;
        for lane in 0_u64..16 {
            let mixed = gid
                .wrapping_mul(2_654_435_761)
                .wrapping_add(lane.wrapping_mul(2_246_822_519));
            let word = u32::try_from(mixed & 0xffff_ffff).unwrap_or(0);
            bytes.extend_from_slice(&word.to_le_bytes());
        }
    }
    bytes
}

fn token_checksum(output: &[u8]) -> i64 {
    let mut checksum: i64 = 0;
    for token in 0..TOKEN_COUNT {
        let offset = token * 4;
        let bytes = [
            output[offset],
            output[offset + 1],
            output[offset + 2],
            output[offset + 3],
        ];
        let contribution = i64::from(u32::from_le_bytes(bytes));
        let token_value = i64::try_from(token).unwrap_or(0);
        checksum = (checksum * 131 + contribution + token_value * 17 + 5) & 0xffff_ffff;
    }
    checksum
}

#[allow(clippy::too_many_lines)]
pub fn run_gpu_bench(path: &str, kernel: &str, runs: usize) -> Result<u8, CliError> {
    use bpc_rt::nvcuda::{DeviceBuffer, KernelArgument, NvCuda};

    let unavailable = |reason: &str| -> Result<u8, CliError> {
        let text = format!("gpu-bench: unavailable ({reason})\n");
        write_stdout(text.as_bytes()).map(|()| 0)
    };
    let cuda = match NvCuda::load() {
        Ok(cuda) => cuda,
        Err(error) => return unavailable(&format!("cannot load nvcuda driver library: {error}")),
    };
    let device = match cuda.first_device() {
        Ok(device) => device,
        Err(error) => return unavailable(&format!("no CUDA device: {error}")),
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
    let mut buffers = Vec::with_capacity(4);
    for id in 0_u64..4 {
        let bytes = token_buffer(id);
        let buffer = DeviceBuffer::from_bytes(&cuda, &bytes)
            .map_err(|error| CliError::Runtime(format!("CUDA buffer upload failed: {error}")))?;
        buffers.push(buffer);
    }
    let output = DeviceBuffer::new(&cuda, OUTPUT_BYTES)
        .map_err(|error| CliError::Runtime(format!("CUDA output allocation failed: {error}")))?;
    let scratch = DeviceBuffer::from_bytes(&cuda, &vec![0_u8; SCRATCH_BYTES])
        .map_err(|error| CliError::Runtime(format!("CUDA scratch upload failed: {error}")))?;
    let arguments = [
        KernelArgument::DevicePtr(buffers[0].pointer()),
        KernelArgument::DevicePtr(buffers[1].pointer()),
        KernelArgument::DevicePtr(buffers[2].pointer()),
        KernelArgument::DevicePtr(buffers[3].pointer()),
        KernelArgument::DevicePtr(output.pointer()),
        KernelArgument::DevicePtr(scratch.pointer()),
    ];
    let block = [u32::try_from(TOKEN_COUNT).unwrap_or(1), 1, 1];
    let start = bpc_rt::nvcuda::CudaEvent::new(&cuda)
        .map_err(|error| CliError::Runtime(format!("CUDA event creation failed: {error}")))?;
    let end = bpc_rt::nvcuda::CudaEvent::new(&cuda)
        .map_err(|error| CliError::Runtime(format!("CUDA event creation failed: {error}")))?;
    let mut minimum_ms = f64::MAX;
    let mut total_ms = 0.0_f64;
    for _ in 0..runs {
        start
            .record()
            .map_err(|error| CliError::Runtime(format!("CUDA event record failed: {error}")))?;
        function
            .launch([1, 1, 1], block, 0, &arguments)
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
    let mut output_bytes = vec![0_u8; OUTPUT_BYTES];
    output
        .read(&mut output_bytes)
        .map_err(|error| CliError::Runtime(format!("CUDA readback failed: {error}")))?;
    let checksum = token_checksum(&output_bytes);
    let run_count = f64::from(u32::try_from(runs).unwrap_or(1));
    let average_ms = total_ms / run_count;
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

pub fn run_spirv(path: &str, output: Option<&str>, local_size: &str) -> Result<u8, CliError> {
    let program = pipeline::lower_file(path)?;
    let size = parse_local_size(local_size)?;
    let options = bpc_backend::spirv::SpirvOptions::new(size)
        .map_err(|error| CliError::Runtime(error.to_string()))?;
    let bytes = bpc_backend::spirv::generate_bytes(&program, &options)
        .map_err(|error| CliError::Runtime(error.to_string()))?;
    write_output(output, &bytes)
}
