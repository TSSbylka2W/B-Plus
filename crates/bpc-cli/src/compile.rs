use crate::args::{Backend, Target};
use crate::args_free::FreeOptions;
use crate::error::CliError;
use crate::hybrid;
use crate::native;
use crate::pipeline;
use bpc_mir::MirProgram;
use std::path::PathBuf;

#[derive(Clone, Copy, Eq, PartialEq)]
enum Mode {
    Run,
    Build,
}

#[derive(Clone, Copy)]
struct Request<'a> {
    program: &'a MirProgram,
    source: &'a str,
    mode: Mode,
    target: Option<Target>,
    output: Option<&'a str>,
    backend: Option<Backend>,
    release: bool,
    profile: bool,
    freestanding: Option<&'a FreeOptions>,
}

pub fn run(
    path: &str,
    target: Option<Target>,
    output: Option<&str>,
    backend: Option<Backend>,
    release: bool,
    profile: bool,
    freestanding: Option<&FreeOptions>,
    opt_report: bool,
) -> Result<u8, CliError> {
    crate::pipeline_policy::set_compile_mode(profile, release);
    let program = pipeline::lower_file(path)?;
    emit_opt_report(opt_report)?;
    execute(Request {
        program: &program,
        source: path,
        mode: Mode::Run,
        target,
        output,
        backend,
        release,
        profile,
        freestanding,
    })
}

pub fn build(
    path: &str,
    target: Option<Target>,
    output: Option<&str>,
    backend: Option<Backend>,
    release: bool,
    profile: bool,
    freestanding: Option<&FreeOptions>,
    opt_report: bool,
) -> Result<u8, CliError> {
    crate::pipeline_policy::set_compile_mode(profile, release);
    let program = pipeline::lower_file(path)?;
    emit_opt_report(opt_report)?;
    execute(Request {
        program: &program,
        source: path,
        mode: Mode::Build,
        target,
        output,
        backend,
        release,
        profile,
        freestanding,
    })
}

fn emit_opt_report(enabled: bool) -> Result<(), CliError> {
    if !enabled {
        return Ok(());
    }
    let report = bpc_mir::take_opt_report();
    native::write_stdout(report.render().as_bytes())
}

fn execute(request: Request<'_>) -> Result<u8, CliError> {
    let Request {
        program,
        source,
        mode,
        target,
        output,
        backend,
        release,
        profile,
        freestanding,
    } = request;
    if freestanding.is_some() && backend == Some(Backend::Llvm) {
        return Err(CliError::Runtime(
            "LLVM backend does not support freestanding mode; use `--backend native`".to_owned(),
        ));
    }
    if freestanding.is_some() && backend == Some(Backend::Vm) {
        return Err(CliError::Runtime(
            "VM backend does not support freestanding mode".to_owned(),
        ));
    }
    let chosen = backend.unwrap_or_else(|| {
        let host_target = target.is_none_or(Target::is_host);
        if freestanding.is_none() && host_target && bpc_llvm::clang_available() {
            Backend::Llvm
        } else {
            Backend::Native
        }
    });
    if profile && chosen != Backend::Llvm {
        return Err(CliError::Runtime(
            "profile instrumentation requires the LLVM backend".to_owned(),
        ));
    }
    let _ = release;
    if chosen == Backend::Vm {
        if mode == Mode::Build {
            return Err(CliError::Runtime(
                "VM backend only supports `bpc run`, not `bpc build`".to_owned(),
            ));
        }
        let output = bpc_vm::run_program(program)
            .map_err(|error| CliError::Runtime(format!("vm runtime error: {error}")))?;
        native::write_stdout(&output.stdout)?;
        return Ok(0);
    }
    if chosen == Backend::Llvm {
        let host = target.unwrap_or_else(Target::host);
        if !host.is_host() {
            return Err(CliError::Runtime(format!(
                "LLVM backend supports only the host target, not {host:?}"
            )));
        }
        if mode == Mode::Build {
            let output = output.map_or_else(|| default_output(source, host), str::to_owned);
            return hybrid::build_llvm(program, &output, release).map(|()| 0);
        }
        return hybrid::run_llvm(program, output, release);
    }
    let target = target.unwrap_or_else(Target::host);
    let bytes = native::image(program, target, freestanding)?;
    if mode == Mode::Build {
        let output = output.map_or_else(|| default_output(source, target), str::to_owned);
        native::write_image(&bytes, &output)?;
        return Ok(0);
    }
    if freestanding.is_some() {
        let output = output.ok_or_else(|| {
            CliError::Runtime("freestanding builds require `-o <output>`".to_owned())
        })?;
        native::write_image(&bytes, output)?;
        return Err(CliError::Runtime(format!(
            "cannot run a freestanding image on this host; image written to `{output}`"
        )));
    }
    if let Some(output) = output {
        native::write_image(&bytes, output)?;
    }
    if !target.is_host() {
        return Err(CliError::Runtime(format!(
            "cannot run {target:?} image on this host"
        )));
    }
    native::run_image(&bytes, target)
}

fn default_output(source: &str, target: Target) -> String {
    let extension = match target {
        Target::Windows => "exe",
        Target::Linux => "elf",
        Target::X86_64None => "bin",
    };
    let mut output = PathBuf::from(source);
    output.set_extension(extension);
    output.to_string_lossy().into_owned()
}
