use crate::args::{self, Backend, Command, Target};
use crate::error::CliError;
use crate::native;
use crate::pipeline;
use std::io::Write;

pub const HELP: &str = "bpc - the B+ compiler

Usage:
  bpc run <file> [--target windows|linux] [-o <output>] [--backend native|llvm] [--release]
                      build a B+ program and run it when the target matches
  bpc emit-llvm <file> [-o <output.ll>]
                      emit annotated LLVM IR for a B+ program
  bpc check <file>    parse, check and lower a B+ program
  bpc strict <file>   run the strict checker on a B+ program
  bpc test <file>     compile and run inline test blocks from a B+ program
  bpc ir <file>       print the lowered MIR for a B+ program
  bpc hir <file>      print the lowered HIR for a B+ program
  bpc bir <file>      print the lowered BIR for a B+ program
  bpc bpl <file>      alias for bpc bir (B+ to BIR lowering dump)
  bpc cfg <file>      print the MIR control-flow graph
  bpc dom <file>      print the MIR dominator sets and tree
  bpc loops <file>    print natural loops of the MIR
  bpc fmt <file> [-w] format a B+ source file (print it, or rewrite with -w)
  bpc fix <file> [-w] apply safe diagnostic fixes (print it, or rewrite with -w)
  bpc explain <code>  explain an error code (E0000, --format=human|json|agent)
  bpc dll <file> [-o <output.dll>] [-exports a,b]
                      compile to a Windows DLL with an export table
  bpc hlsl <file> [-o <output.hlsl>]
                      generate HLSL from a B+ pipeline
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
        Command::Strict(path) => {
            pipeline::with_source(&path, |source, file| {
                let (program, resolution, checked) = pipeline::frontend(source, file)?;
                bpc_strict::check_strict(&program, &resolution, &checked, file)
                    .map_err(|error| error.into_diagnostics())
            })?;
            write_stdout(b"ok\n").map(|()| 0)
        }
        Command::Test(path) => crate::tester::run(&path),
        Command::Doctor => {
            let text = crate::doctor::run()?;
            write_stdout(text.as_bytes()).map(|()| 0)
        }
        Command::Ir(path) => {
            let program = pipeline::lower_file(&path)?;
            let text = crate::dump::program(&program);
            write_stdout(text.as_bytes()).map(|()| 0)
        }
        Command::Hir(path) => {
            let program = pipeline::with_source(&path, pipeline::lower_hir_source)?;
            let text = crate::dump::hir(&program);
            write_stdout(text.as_bytes()).map(|()| 0)
        }
        Command::Bir(path) => {
            let program = pipeline::with_source(&path, pipeline::lower_bir_source)?;
            let text = crate::dump::bir(&program);
            write_stdout(text.as_bytes()).map(|()| 0)
        }
        Command::Cfg(path) => {
            let program = pipeline::lower_file(&path)?;
            write_stdout(crate::graph::cfg(&program).as_bytes()).map(|()| 0)
        }
        Command::Dom(path) => {
            let program = pipeline::lower_file(&path)?;
            write_stdout(crate::graph::dom(&program).as_bytes()).map(|()| 0)
        }
        Command::Loops(path) => {
            let program = pipeline::lower_file(&path)?;
            write_stdout(crate::graph::loops(&program).as_bytes()).map(|()| 0)
        }
        Command::Fmt { path, write } => {
            let formatted = pipeline::with_source(&path, crate::formatter::format_source)?;
            if write {
                std::fs::write(&path, formatted.as_bytes())
                    .map_err(|error| CliError::io(format!("cannot write `{path}`: {error}")))?;
                Ok(0)
            } else {
                write_stdout(formatted.as_bytes()).map(|()| 0)
            }
        }
        Command::Fix { path, write } => fix_source_file(&path, write).map(|()| 0),
        Command::Explain { code, json } => {
            let entry = crate::explain::lookup(&code).map_err(CliError::usage)?;
            let format = if json {
                crate::explain::Format::Json
            } else {
                crate::explain::Format::Human
            };
            write_stdout(crate::explain::render(entry, format).as_bytes()).map(|()| 0)
        }
        Command::Dll {
            path,
            output,
            exports,
        } => build_dll(&path, output.as_deref(), exports).map(|()| 0),
        Command::Hlsl { path, output } => build_hlsl(&path, output.as_deref()).map(|()| 0),
        Command::EmitLlvm { path, output } => emit_llvm(&path, output.as_deref()).map(|()| 0),
        Command::Run {
            path,
            target,
            output,
            backend,
            release,
        } => run_command(&path, target, output.as_deref(), backend, release),
    }
}

fn emit_llvm(path: &str, output: Option<&str>) -> Result<(), CliError> {
    let program = pipeline::lower_file(path)?;
    let text = crate::hybrid::ir_text(&program)?;
    output.map_or_else(
        || write_stdout(text.as_bytes()),
        |output| {
            std::fs::write(output, text.as_bytes())
                .map_err(|error| CliError::io(format!("cannot write `{output}`: {error}")))
        },
    )
}

fn run_command(
    path: &str,
    target: Option<Target>,
    output: Option<&str>,
    backend: Option<Backend>,
    release: bool,
) -> Result<u8, CliError> {
    let program = pipeline::lower_file(path)?;
    let chosen = backend.unwrap_or_else(|| {
        if release && bpc_llvm::clang_available() {
            Backend::Llvm
        } else {
            Backend::Native
        }
    });
    if chosen == Backend::Llvm {
        if let Some(target) = target
            && !target.is_host()
        {
            return Err(CliError::Runtime(format!(
                "LLVM backend supports only the host target, not {target:?}"
            )));
        }
        return crate::hybrid::run_llvm(&program, output);
    }
    let target = target.unwrap_or_else(Target::host);
    let bytes = native::image(&program, target)?;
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

fn fix_source_file(path: &str, write: bool) -> Result<(), CliError> {
    let (original, fixed) = crate::fixer::fix_file(path)?;
    if !write {
        return write_stdout(fixed.as_bytes());
    }
    if fixed != original {
        std::fs::write(path, fixed.as_bytes())
            .map_err(|error| CliError::io(format!("cannot write `{path}`: {error}")))?;
    }
    Ok(())
}

fn build_dll(path: &str, output: Option<&str>, exports: Vec<String>) -> Result<(), CliError> {
    let (program, declared) = pipeline::with_source(path, pipeline::lower_dll_source)?;
    let mut names = declared;
    names.extend(exports);
    names.sort();
    names.dedup();
    let output = output.map_or_else(|| default_dll_path(path), str::to_owned);
    let module = module_name(&output);
    let bytes = bpc_backend::compile_dll(&program, &names, &module)
        .map_err(|error| CliError::Runtime(format!("backend error: {error}")))?;
    native::write_image(&bytes, &output)
}

fn build_hlsl(path: &str, output: Option<&str>) -> Result<(), CliError> {
    let program = pipeline::with_source(path, pipeline::lower_hir_source)?;
    let text = crate::hlsl::generate(&program)?;
    output.map_or_else(
        || write_stdout(text.as_bytes()),
        |output| {
            std::fs::write(output, text.as_bytes())
                .map_err(|error| CliError::io(format!("cannot write `{output}`: {error}")))
        },
    )
}

fn default_dll_path(path: &str) -> String {
    let mut output = std::path::PathBuf::from(path);
    output.set_extension("dll");
    output.to_string_lossy().into_owned()
}

fn module_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("module.dll")
        .to_owned()
}

fn write_stdout(bytes: &[u8]) -> Result<(), CliError> {
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    handle
        .write_all(bytes)
        .and_then(|()| handle.flush())
        .map_err(|error| CliError::io(format!("cannot write to stdout: {error}")))
}
