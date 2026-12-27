use crate::args::Command;
use crate::error::CliError;
use crate::pipeline;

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

pub fn run_spirv(path: &str, output: Option<&str>, local_size: &str) -> Result<u8, CliError> {
    let program = pipeline::lower_file(path)?;
    let size = parse_local_size(local_size)?;
    let options = bpc_backend::spirv::SpirvOptions::new(size)
        .map_err(|error| CliError::Runtime(error.to_string()))?;
    let bytes = bpc_backend::spirv::generate_bytes(&program, &options)
        .map_err(|error| CliError::Runtime(error.to_string()))?;
    write_output(output, &bytes)
}
