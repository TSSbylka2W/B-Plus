#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    Windows,
    Linux,
    X86_64None,
}

impl Target {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "windows" | "win" => Ok(Self::Windows),
            "linux" => Ok(Self::Linux),
            "x86_64-none" | "none" | "freestanding" => Ok(Self::X86_64None),
            other => Err(format!(
                "unknown target `{other}` (expected `windows`, `linux`, or `x86_64-none`)"
            )),
        }
    }

    pub const fn is_host(self) -> bool {
        (cfg!(windows) && matches!(self, Self::Windows))
            || (cfg!(unix) && matches!(self, Self::Linux))
    }

    pub const fn host() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Backend {
    Vm,
    Native,
    Llvm,
}

impl Backend {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "vm" => Ok(Self::Vm),
            "native" => Ok(Self::Native),
            "llvm" => Ok(Self::Llvm),
            other => Err(format!(
                "unknown backend `{other}` (expected `vm`, `native` or `llvm`)"
            )),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Command {
    Run {
        path: String,
        target: Option<Target>,
        output: Option<String>,
        backend: Option<Backend>,
        release: bool,
        profile: bool,
        freestanding: Option<crate::args_free::FreeOptions>,
        opt_report: bool,
    },
    Build {
        path: String,
        target: Option<Target>,
        output: Option<String>,
        backend: Option<Backend>,
        release: bool,
        profile: bool,
        freestanding: Option<crate::args_free::FreeOptions>,
        opt_report: bool,
    },
    EmitLlvm {
        path: String,
        output: Option<String>,
    },
    Check(String),
    DryRun(String),
    Strict(String),
    Test(String),
    Verify(String),
    Doctor,
    Ir(String),
    Hir(String),
    Bir(String),
    Cfg(String),
    Dom(String),
    Loops(String),
    Graph {
        path: String,
        html: bool,
        output: Option<String>,
    },
    Fmt {
        path: String,
        write: bool,
    },
    Fix {
        path: String,
        write: bool,
    },
    Explain {
        code: String,
        json: bool,
        agent: bool,
    },
    Dll {
        path: String,
        output: Option<String>,
        exports: Vec<String>,
    },
    Hlsl {
        path: String,
        output: Option<String>,
    },
    Ptx {
        path: String,
        output: Option<String>,
        sm: String,
    },
    GpuBench {
        path: String,
        kernel: String,
        runs: usize,
    },
    Spirv {
        path: String,
        output: Option<String>,
        local_size: String,
    },
    SynthAxioms {
        path: String,
        output: Option<String>,
    },
    Bake {
        input: String,
        output: String,
    },
    SynthDeduce {
        path: String,
        goal: String,
        params: Vec<String>,
        requires: Vec<String>,
        substitute: Option<String>,
        output: Option<String>,
    },
    Init {
        path: Option<String>,
    },
    VaultQuery {
        query: String,
        layers: u8,
        budget: usize,
    },
    VaultIndex {
        root: Option<String>,
    },
    VaultSync {
        root: Option<String>,
    },
    Modernize {
        path: String,
        write: bool,
    },
    NeuroTrain {
        steps: usize,
    },
    NeuroSft {
        epochs: usize,
        limit: usize,
    },
    NeuroPretrain {
        corpus: String,
        max_bytes: usize,
        steps: usize,
        vocab: usize,
    },
    NeuroRead {
        path: String,
        limit: usize,
        replay: bool,
    },
    NeuroAgent {
        std_only: bool,
        limit: usize,
        apply: bool,
    },
    NeuroPhase1 {
        docs: usize,
        samples: usize,
        neurons: usize,
        batch: usize,
    },
    NeuroCorpus {
        count: usize,
    },
    NeuroPhase2 {
        tasks: usize,
        batch: usize,
        iterations: usize,
        clippy: bool,
    },
    NeuroDistill {
        epochs: usize,
        limit: usize,
        seed: u64,
    },
    NeuroLive {
        cycles: usize,
        interval_ms: usize,
        pause_poll_ms: usize,
        auto_train: bool,
        auto_rounds: usize,
        auto_tasks: usize,
        auto_batch: usize,
        auto_iterations: usize,
        auto_samples: usize,
        auto_seed: u64,
        say: Option<String>,
    },
    NeuroOptTwist {
        cycles: usize,
        target: String,
    },
    NeuroDuelDaemon {
        iterations: usize,
        target: String,
    },
    NeuroCodeAgent {
        language: String,
        target: String,
        signature: String,
        test: Option<String>,
        batch: usize,
        iterations: usize,
        cargo_check: bool,
    },
    NeuroTaskAgent {
        task: String,
        batch: Option<usize>,
        iterations: Option<usize>,
        cargo_check: bool,
    },
    NeuroFix {
        path: String,
        write: bool,
    },
    NeuroCalibrate {
        root: Option<String>,
    },
    NeuroMigrate {
        root: String,
        iterations: usize,
    },
    NeuroAsk {
        query: String,
        brain: Option<String>,
        root: Option<String>,
        max_new: usize,
    },
    NeuroServe {
        host: String,
        port: u16,
        brain: Option<String>,
        root: Option<String>,
        max_new: usize,
        idle_timeout: u64,
    },
    NeuroProxy {
        listen_host: String,
        listen_port: u16,
        host: String,
        port: u16,
        brain: Option<String>,
        root: Option<String>,
        idle_timeout: u64,
    },
    Llms,
    Mcp,
    Help,
    Version,
}

pub fn parse<I>(args: I) -> Result<Command, String>
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    let Some(first) = iter.next() else {
        return Ok(Command::Help);
    };
    match first.as_str() {
        "run" => crate::args_compile::compile_command(&mut iter, false),
        "build" => crate::args_compile::compile_command(&mut iter, true),
        "check" => path_command(&mut iter, Command::Check),
        "dry-run" => path_command(&mut iter, Command::DryRun),
        "strict" => path_command(&mut iter, Command::Strict),
        "test" => path_command(&mut iter, Command::Test),
        "verify" => path_command(&mut iter, Command::Verify),
        "ir" => path_command(&mut iter, Command::Ir),
        "hir" => path_command(&mut iter, Command::Hir),
        "bir" | "bpl" => path_command(&mut iter, Command::Bir),
        "cfg" => path_command(&mut iter, Command::Cfg),
        "dom" => path_command(&mut iter, Command::Dom),
        "loops" => path_command(&mut iter, Command::Loops),
        "graph" => crate::args_extra::graph_command(&mut iter),
        "fmt" => write_command(&mut iter, |path, write| Command::Fmt { path, write }),
        "fix" => write_command(&mut iter, |path, write| Command::Fix { path, write }),
        "explain" => crate::args_extra::explain_command(&mut iter),
        "dll" => crate::args_extra::dll_command(&mut iter),
        "hlsl" => crate::args_extra::hlsl_command(&mut iter),
        "ptx" => crate::gpu_cmd::ptx_command(&mut iter),
        "gpu-bench" => crate::gpu_cmd::gpu_bench_command(&mut iter),
        "spirv" => crate::gpu_cmd::spirv_command(&mut iter),
        "synth" => crate::args_synth::synth_command(&mut iter),
        "vault" => crate::args_vault::vault_command(&mut iter),
        "modernize" => write_command(&mut iter, |path, write| Command::Modernize { path, write }),
        "neuro" => crate::args_neuro::neuro_command(&mut iter),
        "bake" => bake_command(&mut iter),
        "emit-llvm" => crate::args_extra::emit_llvm_command(&mut iter),
        "llms" => reject_extra(&mut iter, Command::Llms),
        "init" => init_command(&mut iter),
        "mcp" => reject_extra(&mut iter, Command::Mcp),
        "doctor" => reject_extra(&mut iter, Command::Doctor),
        "--version" | "-V" | "version" => reject_extra(&mut iter, Command::Version),
        "--help" | "-h" | "help" => reject_extra(&mut iter, Command::Help),
        other if other.starts_with('-') => Err(format!("unknown option `{other}`")),
        other => crate::args_compile::compile_command(
            &mut std::iter::once(other.to_owned()).chain(iter),
            false,
        ),
    }
}
mod args_part1;
pub use self::args_part1::*;
