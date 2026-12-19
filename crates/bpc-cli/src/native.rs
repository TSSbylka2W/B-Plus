use crate::args::Target;
use crate::error::CliError;
use bpc_mir::MirProgram;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn image(program: &MirProgram, target: Target) -> Result<Vec<u8>, CliError> {
    let result = match target {
        Target::Windows => bpc_backend::compile_pe(program),
        Target::Linux => bpc_backend::compile_elf(program),
    };
    result.map_err(|error| CliError::Runtime(format!("backend error: {error}")))
}

pub fn write_image(bytes: &[u8], path: &str) -> Result<(), CliError> {
    std::fs::write(path, bytes)
        .map_err(|error| CliError::io(format!("cannot write `{path}`: {error}")))
}

pub fn run_image(bytes: &[u8], target: Target) -> Result<u8, CliError> {
    let path = temp_path(target);
    std::fs::write(&path, bytes)
        .map_err(|error| CliError::io(format!("cannot write temporary image: {error}")))?;
    #[cfg(unix)]
    make_executable(&path)?;
    let status = Command::new(&path).status().map_err(|error| {
        CliError::io(format!(
            "cannot execute `{}`: {error}",
            path.to_string_lossy()
        ))
    });
    let removed = std::fs::remove_file(&path);
    let status = status?;
    if removed.is_err() {
        return Err(CliError::io("cannot remove temporary image"));
    }
    Ok(u8::try_from(status.code().unwrap_or(1)).unwrap_or(1))
}

fn temp_path(target: Target) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let name = match target {
        Target::Windows => format!("bpc_run_{}_{nanos}.exe", std::process::id()),
        Target::Linux => format!("bpc_run_{}_{nanos}.elf", std::process::id()),
    };
    std::env::temp_dir().join(name)
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), CliError> {
    use std::os::unix::fs::PermissionsExt;
    let mut permissions = std::fs::metadata(path)
        .map_err(|error| CliError::io(format!("cannot stat temporary image: {error}")))?
        .permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(path, permissions)
        .map_err(|error| CliError::io(format!("cannot mark temporary image executable: {error}")))
}
