use crate::args::{self, Command, Target};
use crate::error::CliError;
use crate::native;
use crate::pipeline;
use std::io::Write;

pub const HELP: &str = "bpc - the B+ compiler

Usage:
  bpc run <file> [--target windows|linux] [-o <output>]
                      build a B+ program and run it when the target matches
  bpc check <file>    parse, check and lower a B+ program
  bpc ir <file>       print the lowered MIR for a B+ program
  bpc doctor          run compiler and backend self-checks
  bpc --version       print the compiler version
  bpc --help          print this help
";

pub fn dispatch<I>(args: I) -> Result<u8, CliError>
where
    I: IntoIterator<Item = String>,
{
    match args::parse(args).map_err(CliError::usage)? {
        Command::Help => write_stdout(HELP.as_bytes()).map(|()| 0),
        Command::Version => {
            write_stdout(concat!("bpc ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()).map(|()| 0)
        }
        Command::Check(path) => {
            let _program = pipeline::lower_file(&path)?;
            write_stdout(b"ok\n").map(|()| 0)
        }
        Command::Doctor => {
            let text = crate::doctor::run()?;
            write_stdout(text.as_bytes()).map(|()| 0)
        }
        Command::Ir(path) => {
            let program = pipeline::lower_file(&path)?;
            let text = crate::dump::program(&program);
            write_stdout(text.as_bytes()).map(|()| 0)
        }
        Command::Run {
            path,
            target,
            output,
        } => {
            let program = pipeline::lower_file(&path)?;
            let target = target.unwrap_or_else(Target::host);
            let bytes = native::image(&program, target)?;
            if let Some(output) = output {
                native::write_image(&bytes, &output)?;
            }
            if !target.is_host() {
                return Err(CliError::Runtime(format!(
                    "cannot run {target:?} image on this host"
                )));
            }
            native::run_image(&bytes, target)
        }
    }
}

fn write_stdout(bytes: &[u8]) -> Result<(), CliError> {
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    handle
        .write_all(bytes)
        .and_then(|()| handle.flush())
        .map_err(|error| CliError::io(format!("cannot write to stdout: {error}")))
}
