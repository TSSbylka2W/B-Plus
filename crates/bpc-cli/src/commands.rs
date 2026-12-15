use crate::args::{self, Command};
use crate::error::CliError;
use crate::pipeline;
use std::io::{Read, Write};

pub const HELP: &str = "bpc - the B+ compiler

Usage:
  bpc run <file>      compile and run a B+ program
  bpc check <file>    parse, check and lower a B+ program
  bpc --version       print the compiler version
  bpc --help          print this help
";

pub fn dispatch<I>(args: I) -> Result<(), CliError>
where
    I: IntoIterator<Item = String>,
{
    match args::parse(args).map_err(CliError::usage)? {
        Command::Help => write_stdout(HELP.as_bytes()),
        Command::Version => {
            write_stdout(concat!("bpc ", env!("CARGO_PKG_VERSION"), "\n").as_bytes())
        }
        Command::Check(path) => {
            let _program = pipeline::lower_file(&path)?;
            write_stdout(b"ok\n")
        }
        Command::Run(path) => {
            let program = pipeline::lower_file(&path)?;
            let input = if bpc_vm::uses_stdin(&program) {
                read_stdin()?
            } else {
                Vec::new()
            };
            let output = bpc_vm::run_program_with_input(&program, &input)
                .map_err(|error| CliError::Runtime(error.to_string()))?;
            write_stdout(&output.stdout)
        }
    }
}

fn read_stdin() -> Result<Vec<u8>, CliError> {
    let mut input = Vec::new();
    std::io::stdin()
        .read_to_end(&mut input)
        .map_err(|error| CliError::io(format!("cannot read stdin: {error}")))?;
    Ok(input)
}

fn write_stdout(bytes: &[u8]) -> Result<(), CliError> {
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    handle
        .write_all(bytes)
        .and_then(|()| handle.flush())
        .map_err(|error| CliError::io(format!("cannot write to stdout: {error}")))
}
