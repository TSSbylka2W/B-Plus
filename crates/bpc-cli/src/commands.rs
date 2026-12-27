use crate::args::Command;
use crate::error::CliError;
use crate::native::{self, write_stdout};
use crate::pipeline;

pub const HELP: &str = "bpc - the B-Plus compiler

Usage:
  bpc run <file> [--target windows|linux|x86_64-none] [-o <output>] [--backend vm|native|llvm] [--release]
          [--freestanding] [--flat] [--base <addr>] [--entry <name>] [--opt-report] [--dry-run]
                      build a B-Plus program and run it when the target matches
  bpc build <file> [--target windows|linux|x86_64-none] [-o <output>] [--backend native|llvm] [--release]
          [--freestanding] [--flat] [--base <addr>] [--entry <name>] [--opt-report] [--dry-run]
                      build a B-Plus program to an executable or firmware image
  bpc dry-run <file>  symbolic in-memory hazard check without building (ok or findings)
  bpc emit-llvm <file> [-o <output.ll>]
                      emit annotated LLVM IR for a B-Plus program
  bpc check <file>    parse, check and lower a B-Plus program
  bpc strict <file>   run the strict checker on a B-Plus program
  bpc test <file>     compile and run inline test blocks from a B-Plus program
  bpc ir <file>       print the lowered MIR for a B-Plus program
  bpc hir <file>      print the lowered HIR for a B-Plus program
  bpc bir <file>      print the lowered BIR for a B-Plus program
  bpc bpl <file>      alias for bpc bir (B-Plus to BIR lowering dump)
  bpc cfg <file>      print the MIR control-flow graph
  bpc dom <file>      print the MIR dominator sets and tree
  bpc loops <file>    print natural loops of the MIR
  bpc graph <file> [--mermaid|--html] [-o <output>]
                      render the PLAN state machine and pipeline stages
                      as Mermaid source (default) or a self-contained HTML page
  bpc fmt <file> [-w] format a B-Plus source file (print it, or rewrite with -w)
  bpc fix <file> [-w] apply safe diagnostic fixes (print it, or rewrite with -w)
  bpc explain <code>  explain an error code (E0000, --format=human|json|agent)
  bpc dll <file> [-o <output.dll>] [-exports a,b]
                      compile to a Windows DLL with an export table
  bpc hlsl <file> [-o <output.hlsl>]
                      generate HLSL from a B-Plus pipeline
  bpc ptx <file> [-o <output.ptx>] [--sm sm_120]
                      generate PTX for #[gpu] kernels
  bpc spirv <file> [-o <output.spv>] [--local-size X,Y,Z]
                      generate SPIR-V for #[gpu] kernels
  bpc synth axioms <file> [-o <output.bpc-axioms>]
                      collect #[total] contracts into an axiom database
  bpc synth deduce <file> --goal <expr> [--param name:type]... [--require <expr>]...
          [--substitute <callee>] [-o <output.bplus>]
                      compose axioms for a target ensures and verify via bpc-strict;
                      rewrite call sites of <callee> with the deduced body
  bpc bake <weights.bin> [-o <layer_metal.bplus>]
                      compile sparse BPLW weights into a #[plastic] B-Plus layer
  bpc doctor          run compiler and backend self-checks
  bpc llms            print the LLM-oriented B-Plus guide (llms.txt)
  bpc init [dir]      create a starter B-Plus project (main.bplus and llms.txt)
  bpc mcp             run the Model Context Protocol server on stdin/stdout
  bpc --version       print the compiler version
  bpc --help          print this help
";

pub fn dispatch<I>(args: I) -> Result<u8, CliError>
where
    I: IntoIterator<Item = String>,
{
    let command = crate::args::parse(args).map_err(CliError::usage)?;
    if let Some(result) = dispatch_tooling(&command) {
        return result;
    }
    match command {
        Command::Run {
            path,
            target,
            output,
            backend,
            release,
            freestanding,
            opt_report,
        } => crate::compile::run(
            &path,
            target,
            output.as_deref(),
            backend,
            release,
            freestanding.as_ref(),
            opt_report,
        ),
        Command::Build {
            path,
            target,
            output,
            backend,
            release,
            freestanding,
            opt_report,
        } => crate::compile::build(
            &path,
            target,
            output.as_deref(),
            backend,
            release,
            freestanding.as_ref(),
            opt_report,
        ),
        Command::Help => write_stdout(HELP.as_bytes()).map(|()| 0),
        Command::Version => {
            let version = concat!("bpc ", env!("CARGO_PKG_VERSION"), "\n").replace('-', ".");
            write_stdout(version.as_bytes()).map(|()| 0)
        }
        Command::Llms | Command::Init { .. } | Command::Mcp => Ok(0),
        other => dispatch_inspect(other),
    }
}

fn dispatch_inspect(command: Command) -> Result<u8, CliError> {
    match command {
        Command::Check(path) => {
            pipeline::with_source(&path, crate::check_cache::check_source)?;
            write_stdout(b"ok\n").map(|()| 0)
        }
        Command::DryRun(path) => pipeline::dry_run(&path),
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
            write_stdout(crate::dump::program(&program).as_bytes()).map(|()| 0)
        }
        Command::Hir(path) => {
            let program = pipeline::with_source(&path, pipeline::lower_hir_source)?;
            write_stdout(crate::dump::hir(&program).as_bytes()).map(|()| 0)
        }
        Command::Bir(path) => {
            let program = pipeline::with_source(&path, pipeline::lower_bir_source)?;
            write_stdout(crate::dump::bir(&program).as_bytes()).map(|()| 0)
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
        Command::Graph { path, html, output } => {
            build_diagram(&path, html, output.as_deref()).map(|()| 0)
        }
        Command::Fmt { path, write } => format_source(&path, write).map(|()| 0),
        Command::Fix { path, write } => fix_source_file(&path, write).map(|()| 0),
        Command::Explain { code, json } => explain_code(&code, json).map(|()| 0),
        Command::Dll {
            path,
            output,
            exports,
        } => build_dll(&path, output.as_deref(), exports).map(|()| 0),
        Command::Hlsl { path, output } => build_hlsl(&path, output.as_deref()).map(|()| 0),
        Command::Ptx { path, output, sm } => {
            crate::gpu_cmd::run_ptx(&path, output.as_deref(), &sm)
        }
        Command::Spirv { path, output, local_size } => {
            crate::gpu_cmd::run_spirv(&path, output.as_deref(), &local_size)
        }
        Command::EmitLlvm { path, output } => emit_llvm(&path, output.as_deref()).map(|()| 0),
        Command::Bake { input, output } => crate::bake::run_bake(&input, &output)
            .and_then(|text| write_stdout(text.as_bytes()).map(|()| 0)),
        Command::SynthAxioms { path, output } => crate::synth::run_axioms(&path, output.as_deref())
            .and_then(|text| write_stdout(text.as_bytes()).map(|()| 0)),
        Command::SynthDeduce {
            path,
            goal,
            params,
            requires,
            substitute,
            output,
        } => crate::synth::run_deduce(
            &path,
            &goal,
            &params,
            &requires,
            substitute.as_deref(),
            output.as_deref(),
        )
        .and_then(|text| write_stdout(text.as_bytes()).map(|()| 0)),
        _ => Ok(0),
    }
}

fn format_source(path: &str, write: bool) -> Result<(), CliError> {
    let formatted = pipeline::with_source(path, crate::formatter::format_source)?;
    if write {
        std::fs::write(path, formatted.as_bytes())
            .map_err(|error| CliError::io(format!("cannot write `{path}`: {error}")))?;
        Ok(())
    } else {
        write_stdout(formatted.as_bytes())
    }
}

fn explain_code(code: &str, json: bool) -> Result<(), CliError> {
    let entry = crate::explain::lookup(code).map_err(CliError::usage)?;
    let format = if json {
        crate::explain::Format::Json
    } else {
        crate::explain::Format::Human
    };
    write_stdout(crate::explain::render(entry, format).as_bytes())
}

fn dispatch_tooling(command: &Command) -> Option<Result<u8, CliError>> {
    match command {
        Command::Llms => Some(write_stdout(crate::llms::render().as_bytes()).map(|()| 0)),
        Command::Init { path } => Some(
            crate::init::run(path.as_deref())
                .map_err(CliError::io)
                .and_then(|text| write_stdout(text.as_bytes()).map(|()| 0)),
        ),
        Command::Mcp => Some(crate::mcp::serve().map_err(CliError::Runtime).map(|()| 0)),
        _ => None,
    }
}

fn build_diagram(path: &str, html: bool, output: Option<&str>) -> Result<(), CliError> {
    let program = pipeline::with_source(path, bpc_parser::load_program)?;
    let text = if html {
        crate::graph_html::html(&program, path)
    } else {
        crate::graph_plan::mermaid(&program)
    };
    output.map_or_else(
        || write_stdout(text.as_bytes()),
        |output| {
            std::fs::write(output, text.as_bytes())
                .map_err(|error| CliError::io(format!("cannot write `{output}`: {error}")))
        },
    )
}

fn emit_llvm(path: &str, output: Option<&str>) -> Result<(), CliError> {
    let program = pipeline::lower_file(path)?;
    let text = crate::hybrid::ir_text(&program, false)?;
    output.map_or_else(
        || write_stdout(text.as_bytes()),
        |output| {
            std::fs::write(output, text.as_bytes())
                .map_err(|error| CliError::io(format!("cannot write `{output}`: {error}")))
        },
    )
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
    let name = std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("module.dll");
    name.to_owned()
}
