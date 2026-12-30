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
mod gpu_cmd_part1;
pub use self::gpu_cmd_part1::*;
