use crate::neuro_agent::{AgentTask, QualityPolicy};
use crate::verify_pool_types::{VerifyDiagnostic, diagnostic_item};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[path = "verify_rust_quality_keep.rs"]
mod keep;

static QUALITY_ID: AtomicU64 = AtomicU64::new(1);
const QUALITY_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AsmMetrics {
    pub instructions: usize,
    pub panic_calls: usize,
    pub alloc_calls: usize,
    pub vector_instructions: usize,
    pub stack_bytes: usize,
}

fn quality_dir() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("BPC_NEURO_ORACLE_DIR") {
        let dir = PathBuf::from(path);
        if fs::create_dir_all(&dir).is_ok() {
            return Some(dir);
        }
    }
    if let Some(dir) = crate::sandbox_tmp::sandbox_subdir("bpc-neuro-quality") {
        return Some(dir);
    }
    let target = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("target")
        .join("neuro_oracle");
    if fs::create_dir_all(&target).is_ok() {
        return Some(target);
    }
    let fallback = std::env::temp_dir().join("bpc-neuro-quality");
    fs::create_dir_all(&fallback).ok()?;
    Some(fallback)
}

pub fn analyze_asm(asm: &str) -> AsmMetrics {
    let mut metrics = AsmMetrics::default();
    for raw in asm.lines() {
        let line = raw.trim();
        if line.is_empty()
            || line.starts_with('.')
            || line.starts_with('#')
            || line.starts_with(';')
            || line.ends_with(':')
        {
            continue;
        }
        let mut parts = line.splitn(2, char::is_whitespace);
        let op = parts.next().unwrap_or("");
        let rest = parts.next().unwrap_or("").to_ascii_lowercase();
        if op.is_empty() || !op.starts_with(|ch: char| ch.is_ascii_alphabetic()) {
            continue;
        }
        metrics.instructions = metrics.instructions.saturating_add(1);
        if keep::is_call(op) {
            if rest.contains("panic")
                || rest.contains("bounds_check")
                || rest.contains("expect_failed")
                || rest.contains("unwrap_failed")
            {
                metrics.panic_calls = metrics.panic_calls.saturating_add(1);
            }
            if rest.contains("__rust_alloc")
                || rest.contains("__rust_dealloc")
                || rest.contains("__rust_realloc")
                || rest.contains("_zn5alloc")
            {
                metrics.alloc_calls = metrics.alloc_calls.saturating_add(1);
            }
        }
        if rest.contains("xmm")
            || rest.contains("ymm")
            || rest.contains("zmm")
            || op.starts_with("vpshuf")
        {
            metrics.vector_instructions = metrics.vector_instructions.saturating_add(1);
        }
        let stack = keep::sub_rsp_bytes(op, &rest);
        if stack > metrics.stack_bytes {
            metrics.stack_bytes = stack;
        }
    }
    metrics
}

fn push_metric(out: &mut Vec<VerifyDiagnostic>, code: &str, message: &str, end: u32) {
    out.push(diagnostic_item(code, message, 0, end, false));
}

pub fn lint_asm(
    policy: QualityPolicy,
    metrics: &AsmMetrics,
    source_len: usize,
) -> Vec<VerifyDiagnostic> {
    let end = u32::try_from(source_len.min(1)).unwrap_or(1);
    let mut out = Vec::new();
    if policy.zero_alloc && metrics.alloc_calls > 0 {
        push_metric(
            &mut out,
            "E-QUALITY-ALLOC",
            &format!("asm contains {} heap allocation calls", metrics.alloc_calls),
            end,
        );
    }
    if policy.forbid_panic && metrics.panic_calls > 0 {
        push_metric(
            &mut out,
            "E-QUALITY-PANIC",
            &format!("asm contains {} panic/bounds paths", metrics.panic_calls),
            end,
        );
    }
    if policy.require_simd && metrics.vector_instructions == 0 {
        push_metric(
            &mut out,
            "E-QUALITY-SIMD",
            "asm contains no vector instructions",
            end,
        );
    }
    if let Some(limit) = policy.max_instructions
        && metrics.instructions > usize::try_from(limit).unwrap_or(usize::MAX)
    {
        push_metric(
            &mut out,
            "E-QUALITY-INSTR",
            &format!(
                "asm instruction count {} exceeds limit {limit}",
                metrics.instructions
            ),
            end,
        );
    }
    if let Some(limit) = policy.max_stack_bytes
        && metrics.stack_bytes > usize::try_from(limit).unwrap_or(usize::MAX)
    {
        push_metric(
            &mut out,
            "E-QUALITY-STACK",
            &format!(
                "asm stack frame {} exceeds limit {limit}",
                metrics.stack_bytes
            ),
            end,
        );
    }
    out
}

fn run_rustc(command: &mut Command, dir: &Path, stem: &str) -> Result<bool, String> {
    let stdout_path = dir.join(format!("{stem}.stdout"));
    let stderr_path = dir.join(format!("{stem}.stderr"));
    let stdout = fs::File::create(&stdout_path).map_err(|error| error.to_string())?;
    let stderr = fs::File::create(&stderr_path).map_err(|error| error.to_string())?;
    command.stdout(Stdio::from(stdout));
    command.stderr(Stdio::from(stderr));
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => return Err(error.to_string()),
        }
        if started.elapsed() > QUALITY_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err("timeout".to_owned());
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    Ok(status.success())
}

fn compile_asm(
    source: &str,
    entry: &str,
    dir: &Path,
    stem: &str,
) -> Result<AsmMetrics, VerifyDiagnostic> {
    let lib_path = dir.join(format!("{stem}.rs"));
    let asm_path = dir.join(format!("{stem}.s"));
    let end = u32::try_from(source.len().min(1)).unwrap_or(1);
    let kept = keep::keep_entry(source, entry);
    if let Err(error) = fs::write(&lib_path, kept.as_bytes()) {
        return Err(diagnostic_item(
            "E-QUALITY-IO",
            &format!("cannot write quality source: {error}"),
            0,
            end,
            false,
        ));
    }
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let mut command = Command::new(rustc);
    command
        .arg("--edition=2021")
        .arg("--crate-type=lib")
        .arg("--emit=asm")
        .args(["-C", "opt-level=3"])
        .arg("-o")
        .arg(&asm_path)
        .arg(&lib_path);
    let result = match run_rustc(&mut command, dir, &format!("{stem}.asm")) {
        Ok(true) => fs::read_to_string(&asm_path)
            .map(|asm| analyze_asm(&asm))
            .map_err(|error| {
                diagnostic_item(
                    "E-QUALITY-IO",
                    &format!("cannot read asm output: {error}"),
                    0,
                    end,
                    false,
                )
            }),
        Ok(false) => Err(diagnostic_item(
            "E-QUALITY-COMPILE",
            "optimized asm build failed",
            0,
            end,
            false,
        )),
        Err(error) => Err(diagnostic_item(
            "E-QUALITY-IO",
            &format!("rustc quality build failed: {error}"),
            0,
            end,
            false,
        )),
    };
    for path in [
        lib_path,
        asm_path,
        dir.join(format!("{stem}.asm.stdout")),
        dir.join(format!("{stem}.asm.stderr")),
    ] {
        let _ = crate::safety_guard::safe_remove_file(&path);
    }
    result
}

pub fn source_asm_metrics(source: &str, entry: &str) -> Option<AsmMetrics> {
    let dir = quality_dir()?;
    let id = QUALITY_ID.fetch_add(1, Ordering::Relaxed);
    let stem = format!("asm_{}_{id}", std::process::id());
    compile_asm(source, entry, &dir, &stem).ok()
}

pub fn verify_rust_quality(task: &AgentTask, source: &str) -> Vec<VerifyDiagnostic> {
    let policy = task.quality;
    if !policy.enabled() {
        return Vec::new();
    }
    let Some(dir) = quality_dir() else {
        let end = u32::try_from(source.len().min(1)).unwrap_or(1);
        return vec![diagnostic_item(
            "E-QUALITY-IO",
            "cannot create quality directory",
            0,
            end,
            false,
        )];
    };
    let id = QUALITY_ID.fetch_add(1, Ordering::Relaxed);
    let stem = format!("quality_{}_{id}", std::process::id());
    let entry = crate::decoder_guard::parse_contract(&task.signature).name;
    match compile_asm(source, &entry, &dir, &stem) {
        Ok(metrics) => lint_asm(policy, &metrics, source.len()),
        Err(diagnostic) => vec![diagnostic],
    }
}
