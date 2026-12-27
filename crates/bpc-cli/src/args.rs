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
        freestanding: Option<crate::args_free::FreeOptions>,
        opt_report: bool,
    },
    Build {
        path: String,
        target: Option<Target>,
        output: Option<String>,
        backend: Option<Backend>,
        release: bool,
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
    Modernize {
        path: String,
        write: bool,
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

fn bake_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut input: Option<String> = None;
    let mut output: Option<String> = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-o" | "--output" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `-o`".to_owned())?;
                output = Some(value);
            }
            other if other.starts_with('-') => return Err(format!("unknown option `{other}`")),
            other => {
                if input.is_some() {
                    return Err(format!("unexpected argument `{other}`"));
                }
                input = Some(other.to_owned());
            }
        }
    }
    let input = input.ok_or_else(|| "missing weights file path".to_owned())?;
    let output = output.unwrap_or_else(|| "layer_metal.bplus".to_owned());
    Ok(Command::Bake { input, output })
}

fn write_command<I>(iter: &mut I, build: fn(String, bool) -> Command) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut path: Option<String> = None;
    let mut write = false;
    for arg in iter {
        match arg.as_str() {
            "-w" | "--write" => write = true,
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
    Ok(build(path, write))
}

fn path_command<I>(iter: &mut I, build: fn(String) -> Command) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let Some(path) = iter.next() else {
        return Err("missing source file path".to_owned());
    };
    reject_extra(iter, build(path))
}

fn init_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let path = iter.next();
    if let Some(extra) = iter.next() {
        return Err(format!("unexpected argument `{extra}`"));
    }
    if let Some(path) = &path
        && path.starts_with('-')
    {
        return Err(format!("unknown option `{path}`"));
    }
    Ok(Command::Init { path })
}

fn reject_extra<I>(iter: &mut I, command: Command) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    if let Some(extra) = iter.next() {
        return Err(format!("unexpected argument `{extra}`"));
    }
    Ok(command)
}
