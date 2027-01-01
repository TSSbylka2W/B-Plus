use bpc_mir::{MirInstr, MirProgram, OptimizeOptions};
use std::collections::HashMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const DUEL_INPUT: &str = "5\n9\n";
const WARMUP_RUNS: usize = 1;
const TIMED_RUNS: usize = 3;

pub struct LlvmOracle {
    dir: PathBuf,
    input: PathBuf,
    cache: HashMap<u64, Result<(u64, String), String>>,
    pub compiles: usize,
}

struct Cleanup {
    files: Vec<PathBuf>,
}

impl Cleanup {
    fn new() -> Self {
        Self { files: Vec::new() }
    }

    fn track(&mut self, path: &Path) {
        self.files.push(path.to_path_buf());
    }
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        for path in &self.files {
            let _ = fs::remove_file(path);
        }
    }
}

fn hash_text(text: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn program_hash(program: &MirProgram) -> u64 {
    hash_text(&format!("{program:?}"))
}

fn has_vector_ops(program: &MirProgram) -> bool {
    program
        .functions
        .iter()
        .flat_map(|function| function.blocks.iter())
        .any(|block| {
            block.instrs.iter().any(|instr| {
                matches!(
                    instr,
                    MirInstr::VectorBinary { .. }
                        | MirInstr::VectorCompare { .. }
                        | MirInstr::VectorUnary { .. }
                        | MirInstr::ScanEq { .. }
                        | MirInstr::ShuffleLut { .. }
                        | MirInstr::VectorSimd { .. }
                )
            })
        })
}

pub fn protection_mask(program: &MirProgram, options: OptimizeOptions) -> u8 {
    let vectors = has_vector_ops(program);
    let planned_vector = options.vectorize_first()
        || options.vectorize_second()
        || options.force_lanes.is_some_and(|lanes| lanes > 1);
    let mut mask = 0_u8;
    if vectors || planned_vector {
        mask |= bpc_llvm::LOOP_PROTECT_VECTORIZE;
    }
    if vectors || options.force_unroll() {
        mask |= bpc_llvm::LOOP_PROTECT_UNROLL;
    }
    mask
}

fn tail(text: &[u8]) -> String {
    let lossy = String::from_utf8_lossy(text);
    let trimmed = lossy.trim();
    let start = trimmed.len().saturating_sub(240);
    trimmed.chars().skip(start).collect()
}

impl LlvmOracle {
    pub fn new() -> Self {
        let dir = std::env::temp_dir().join("bpc_opt_llvm_duel");
        let _ = fs::create_dir_all(&dir);
        let input = dir.join("input.txt");
        let _ = fs::write(&input, DUEL_INPUT.as_bytes());
        Self {
            dir,
            input,
            cache: HashMap::new(),
            compiles: 0,
        }
    }

    fn time_exe(&self, exe: &Path) -> Result<(u64, String), String> {
        let mut best = u64::MAX;
        let mut output_text = String::new();
        for run in 0..(WARMUP_RUNS + TIMED_RUNS) {
            let stdin = File::open(&self.input).map_err(|error| format!("stdin: {error}"))?;
            let started = bpc_rt::read_tsc_fenced();
            let output = Command::new(exe)
                .stdin(Stdio::from(stdin))
                .output()
                .map_err(|error| format!("run {}: {error}", exe.display()))?;
            let elapsed = bpc_rt::read_tsc_fenced().saturating_sub(started);
            if !output.status.success() {
                return Err(format!("exit status {}", output.status));
            }
            let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
            if run >= WARMUP_RUNS {
                if output_text.is_empty() {
                    output_text = text;
                } else if output_text != text {
                    return Err("nondeterministic output".to_owned());
                }
                best = best.min(elapsed);
            }
        }
        if best == u64::MAX {
            return Err("no timed runs completed".to_owned());
        }
        Ok((best, output_text))
    }

    fn run_rust(&mut self, source: &str, key: u64) -> Result<(u64, String), String> {
        let stem = format!("r_{key:016x}");
        let rs = self.dir.join(format!("{stem}.rs"));
        let exe = self.dir.join(format!("{stem}.exe"));
        let mut cleanup = Cleanup::new();
        cleanup.track(&rs);
        cleanup.track(&exe);
        fs::write(&rs, source.as_bytes()).map_err(|error| format!("write rs: {error}"))?;
        let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
        let output = Command::new(rustc)
            .args([
                "--edition=2021",
                "-C",
                "opt-level=3",
                "-C",
                "target-cpu=native",
                "-C",
                "lto=thin",
                "-C",
                "codegen-units=1",
                "-C",
                "panic=abort",
                "-C",
                "debug-assertions=off",
                "-C",
                "overflow-checks=off",
                "-o",
            ])
            .arg(&exe)
            .arg(&rs)
            .output()
            .map_err(|error| format!("rustc spawn: {error}"))?;
        if !output.status.success() {
            return Err(format!("rustc failed: {}", tail(&output.stderr)));
        }
        self.time_exe(&exe)
    }

    pub fn measure_rust(&mut self, source: &str, tag: &str) -> Result<(u64, String), String> {
        let key = hash_text(&format!("rust|{tag}|{source}"));
        if let Some(cached) = self.cache.get(&key) {
            return cached.clone();
        }
        self.compiles = self.compiles.saturating_add(1);
        let result = self.run_rust(source, key);
        self.cache.insert(key, result.clone());
        result
    }

    pub fn measure_program(
        &mut self,
        program: &MirProgram,
        mask: u8,
        tag: &str,
    ) -> Result<(u64, String), String> {
        let key = program_hash(program) ^ (u64::from(mask) << 56) ^ hash_text(tag);
        if let Some(cached) = self.cache.get(&key) {
            return cached.clone();
        }
        self.compiles = self.compiles.saturating_add(1);
        let stem = format!("b_{key:016x}");
        let exe = self.dir.join(format!("{stem}.exe"));
        let mut cleanup = Cleanup::new();
        cleanup.track(&exe);
        bpc_llvm::set_loop_protection(mask);
        let emitted = bpc_llvm::emit_release(program);
        bpc_llvm::set_loop_protection(0);
        let result = match emitted {
            Err(error) => Err(format!("llvm emit: {error:?}")),
            Ok(ir) => match bpc_llvm::compile_ir_release(&ir, &exe) {
                Err(error) => Err(format!("llvm compile: {error:?}")),
                Ok(()) => self.time_exe(&exe),
            },
        };
        self.cache.insert(key, result.clone());
        result
    }
}
