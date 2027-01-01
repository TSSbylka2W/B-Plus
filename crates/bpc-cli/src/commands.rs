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
  bpc debug <file>    run a B-Plus program under the stepping debugger
                      (breakpoints, step/next/finish, backtrace, regs, MIR disassembly)
  bpc dap <file>      debug adapter protocol server over stdio for editor tools
  bpc view <file> [-o out.html]
                      render a self-contained HTML page with the source and
                      HIR, BIR, MIR, CFG and LLVM IR side by side
  bpc strict <file>   run the strict checker on a B-Plus program
  bpc test <file>     compile and run inline test blocks from a B-Plus program
  bpc verify <file>   run the 7-axis compiler verification (X-ray, taint, memory, duals, CFG, roofline, VM/native/LLVM/GPU differential)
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
  bpc neuro train [--steps N] run STDP training of the 7D spiking model (~10M synapses)
  bpc neuro agent --std [--limit N] [--apply]
                      verify neuro-improvements of std .bplus files in a sandbox
  bpc neuro fix <file> [-w] compiler-guided neuro fix for a .bplus file
  bpc neuro corpus [--count N] generate clean strict .bplus training modules
  bpc neuro phase1 [--docs N] [--samples N] [--neurons N] [--batch N]
                      train the GPU SNN from scratch on the clean code corpus
  bpc neuro phase2 [--tasks N] [--batch N] [--iterations N] [--no-clippy]
                      run sandbox B-Plus/Rust tasks with dense reward STDP
  bpc neuro agent --task <blueprint.json> [--batch N] [--iterations N] [--cargo]
                      execute an architect blueprint on the GPU SNN with compiler feedback
  bpc neuro calibrate [--root <dir>] collect calibration sources and terminal coverage
  bpc neuro ask \"<query>\" [--brain <brain.bin>] [--root <dir>] [--max-new N]
                      grounded inference over the 7D brain
  bpc explain <code>  explain an error code (E0000, --format=human|json|agent)
  bpc dll <file> [-o <output.dll>] [-exports a,b]
                      compile to a Windows DLL with an export table
  bpc hlsl <file> [-o <output.hlsl>]
                      generate HLSL from a B-Plus pipeline
  bpc ptx <file> [-o <output.ptx>] [--sm sm_120]
                      generate PTX for #[gpu] kernels
  bpc gpu-bench <file> [--kernel <name>] [--runs <count>]
                      launch the #[gpu] kernel through nvcuda, time it and check its checksum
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
    let args = args.into_iter().collect::<Vec<String>>();
    if let Some(result) = crate::debug_cmd::dispatch(&args) {
        return result;
    }
    let command = crate::args::parse(args).map_err(CliError::usage)?;
    if let Some(result) = crate::tooling_cmd::dispatch_tooling(&command) {
        return result;
    }
    match command {
        Command::Run {
            path,
            target,
            output,
            backend,
            release,
            profile,
            freestanding,
            opt_report,
        } => crate::compile::run(crate::compile::CompileOptions {
            path: &path,
            target,
            output: output.as_deref(),
            backend,
            release,
            profile,
            freestanding: freestanding.as_ref(),
            opt_report,
        }),
        Command::Build {
            path,
            target,
            output,
            backend,
            release,
            profile,
            freestanding,
            opt_report,
        } => crate::compile::build(crate::compile::CompileOptions {
            path: &path,
            target,
            output: output.as_deref(),
            backend,
            release,
            profile,
            freestanding: freestanding.as_ref(),
            opt_report,
        }),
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
            let outcome = pipeline::with_source(&path, crate::check_cache::check_source);
            crate::tooling_cmd::auto_sync_workspace();
            outcome?;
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
        Command::Verify(path) => crate::verify::run(&path),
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
        Command::Fmt { path, write } => crate::tooling_cmd::format_source(&path, write).map(|()| 0),
        Command::Fix { path, write } => {
            crate::tooling_cmd::fix_source_file(&path, write).map(|()| 0)
        }
        Command::Explain { code, json, agent } => {
            crate::tooling_cmd::explain_code(&code, json, agent).map(|()| 0)
        }
        Command::Dll {
            path,
            output,
            exports,
        } => build_dll(&path, output.as_deref(), exports).map(|()| 0),
        Command::Hlsl { path, output } => build_hlsl(&path, output.as_deref()).map(|()| 0),
        Command::Ptx { path, output, sm } => crate::gpu_cmd::run_ptx(&path, output.as_deref(), &sm),
        Command::GpuBench { path, kernel, runs } => {
            crate::gpu_cmd::run_gpu_bench(&path, &kernel, runs)
        }
        Command::Spirv {
            path,
            output,
            local_size,
        } => crate::gpu_cmd::run_spirv(&path, output.as_deref(), &local_size),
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
mod commands_ext1;
pub use self::commands_ext1::*;
