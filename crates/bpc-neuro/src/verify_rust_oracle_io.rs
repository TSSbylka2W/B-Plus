use crate::oracle_test_output::{parse_rust_test_output, rust_failure_message, rust_progress};
use crate::rust_oracle_json::parse_rustc_json;
use crate::verify_pool_types::{VerifyDiagnostic, diagnostic_item, diagnostic_progress};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

#[path = "verify_rust_oracle_gate.rs"]
mod gate;
pub(super) use gate::acquire;

pub(super) const COMPILE_TIMEOUT: Duration = Duration::from_secs(6);
pub(super) const TEST_TIMEOUT: Duration = Duration::from_secs(2);

pub(super) fn oracle_dir() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("BPC_NEURO_ORACLE_DIR") {
        let dir = PathBuf::from(path);
        if fs::create_dir_all(&dir).is_ok() {
            return Some(dir);
        }
    }
    let pool = std::env::var("BPC_ORACLE_POOL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map_or_else(
            || std::env::temp_dir().join("bpc-oracle-pool"),
            PathBuf::from,
        );
    if fs::create_dir_all(pool.join("meta")).is_ok() {
        return Some(pool);
    }
    if let Some(dir) = crate::sandbox_tmp::sandbox_subdir("bpc-neuro-oracle") {
        return Some(dir);
    }
    let fallback = std::env::temp_dir().join("bpc-neuro-oracle");
    fs::create_dir_all(&fallback).ok()?;
    Some(fallback)
}

pub(super) fn error_diagnostic(code: &str, message: &str, len: usize) -> VerifyDiagnostic {
    let end = u32::try_from(len.min(1)).unwrap_or(1);
    diagnostic_item(
        code,
        &message.chars().take(240).collect::<String>(),
        0,
        end,
        false,
    )
}

struct Captured {
    success: bool,
    stdout: String,
    stderr: String,
}

fn run_capture(
    command: &mut Command,
    timeout: Duration,
    dir: &Path,
    tag: &str,
) -> Result<Captured, String> {
    let stdout_path = dir.join(format!("{tag}.stdout"));
    let stderr_path = dir.join(format!("{tag}.stderr"));
    let stdout_file = fs::File::create(&stdout_path).map_err(|error| error.to_string())?;
    let stderr_file = fs::File::create(&stderr_path).map_err(|error| error.to_string())?;
    command.stdout(Stdio::from(stdout_file));
    command.stderr(Stdio::from(stderr_file));
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => return Err(error.to_string()),
        }
        if started.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err("timeout".to_owned());
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let stdout = fs::read_to_string(&stdout_path).unwrap_or_default();
    let stderr = fs::read_to_string(&stderr_path).unwrap_or_default();
    Ok(Captured {
        success: status.success(),
        stdout,
        stderr,
    })
}

fn failure_snippet(stdout: &str, stderr: &str) -> String {
    let combined = format!("{stdout}\n{stderr}");
    for line in combined.lines() {
        let trimmed = line.trim();
        if trimmed.contains("panicked")
            || trimmed.contains("assertion")
            || trimmed.contains("FAILED")
            || trimmed.contains("failed")
        {
            return trimmed.chars().take(220).collect();
        }
    }
    combined
        .split_whitespace()
        .collect::<Vec<&str>>()
        .join(" ")
        .chars()
        .take(220)
        .collect()
}

fn rust_lld() -> Option<&'static str> {
    static LLD: OnceLock<Option<String>> = OnceLock::new();
    LLD.get_or_init(|| {
        let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
        let output = Command::new(&rustc)
            .arg("--print")
            .arg("target-libdir")
            .output()
            .ok()?;
        let libdir = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
        let candidate = libdir
            .parent()?
            .join("bin")
            .join(format!("rust-lld{}", std::env::consts::EXE_SUFFIX));
        candidate
            .is_file()
            .then(|| candidate.to_string_lossy().into_owned())
    })
    .as_deref()
}

fn compile_arguments(rustc: &str, stem: &str, rs_path: &Path, extra: &[&str]) -> Command {
    let mut compile = Command::new(rustc);
    compile
        .arg("--edition=2021")
        .arg("--test")
        .arg("--error-format=json")
        .arg("--crate-name")
        .arg(format!("bpc_oracle_{stem}"))
        .arg(rs_path);
    for item in extra {
        compile.arg(item);
    }
    if let Some(lld) = rust_lld() {
        compile.arg("-C").arg(format!("linker={lld}"));
    }
    compile
}

fn compile_diagnostics(captured: &Captured, source_len: usize) -> Vec<VerifyDiagnostic> {
    let mut items = parse_rustc_json(&captured.stderr);
    if items.is_empty() {
        items = parse_rustc_json(&captured.stdout);
    }
    if items.is_empty() {
        items.push(error_diagnostic(
            "E-RUST",
            &failure_snippet(&captured.stdout, &captured.stderr),
            source_len,
        ));
    }
    items
}

fn compile_stage(
    rustc: &str,
    stem: &str,
    rs_path: &Path,
    dir: &Path,
    source_len: usize,
    stage: &str,
    extra: &[&str],
) -> (Vec<VerifyDiagnostic>, bool) {
    let mut command = compile_arguments(rustc, stem, rs_path, extra);
    let compiled = run_capture(
        &mut command,
        COMPILE_TIMEOUT,
        dir,
        &format!("{stem}.{stage}"),
    );
    match compiled {
        Ok(captured) if captured.success => (Vec::new(), true),
        Ok(captured) => (compile_diagnostics(&captured, source_len), false),
        Err(error) => (
            vec![error_diagnostic(
                "E-ORACLE-RUSTC",
                &format!("rustc failed to start: {error}"),
                source_len,
            )],
            false,
        ),
    }
}

pub(super) fn compile_rust(
    source_len: usize,
    stem: &str,
    rs_path: &Path,
    exe_path: &Path,
    dir: &Path,
) -> (Vec<VerifyDiagnostic>, bool) {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let exe_text = exe_path.to_string_lossy().into_owned();
    compile_stage(
        &rustc,
        stem,
        rs_path,
        dir,
        source_len,
        "compile",
        &[
            "-o",
            &exe_text,
            "-C",
            "codegen-units=1",
            "-C",
            "strip=debuginfo",
        ],
    )
}

pub(super) fn precheck_rust(
    source_len: usize,
    stem: &str,
    rs_path: &Path,
    dir: &Path,
) -> Vec<VerifyDiagnostic> {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let meta_path = dir.join("meta").join(format!("{stem}.rmeta"));
    let meta_text = meta_path.to_string_lossy().into_owned();
    let (diagnostics, checked) = compile_stage(
        &rustc,
        stem,
        rs_path,
        dir,
        source_len,
        "precheck",
        &["--emit=metadata", "-o", &meta_text],
    );
    if checked { Vec::new() } else { diagnostics }
}

pub(super) fn execute_rust(
    exe_path: &Path,
    rs_path: &Path,
    dir: &Path,
    stem: &str,
    source_len: usize,
) -> Option<VerifyDiagnostic> {
    let mut run = Command::new(exe_path);
    run.arg("--test-threads=1");
    match run_capture(&mut run, TEST_TIMEOUT, dir, &format!("{stem}.run")) {
        Ok(captured) if captured.success => None,
        Ok(captured) => {
            let summary = parse_rust_test_output(&captured.stdout, &captured.stderr);
            let combined = format!("{}\n{}", captured.stdout, captured.stderr);
            let code = if combined.contains("zero-alloc violated") {
                "E-QUALITY-ALLOC"
            } else {
                "E-ORACLE-TEST"
            };
            let mut message = if code == "E-QUALITY-ALLOC" {
                format!("zero-alloc violated: {}", rust_failure_message(&summary))
            } else {
                rust_failure_message(&summary)
            };
            if !message.contains("bpc_call=") {
                let call = crate::oracle_callsite::source_line_at(rs_path, &combined)
                    .and_then(|line| crate::oracle_callsite::assertion_call(&line))
                    .filter(|call| call.contains('('))
                    .or_else(|| crate::oracle_callsite::nearby_context_call(rs_path, &combined));
                if let Some(call) = call {
                    let _ = write!(message, "; bpc_call={call}");
                }
            }
            Some(progress_diagnostic(
                code,
                &message,
                source_len,
                rust_progress(&summary),
            ))
        }
        Err(error) => Some(error_diagnostic(
            "E-ORACLE-TIMEOUT",
            &format!("rust test runner failed: {error}"),
            source_len,
        )),
    }
}

fn progress_diagnostic(
    code: &str,
    message: &str,
    len: usize,
    progress_milli: i32,
) -> VerifyDiagnostic {
    let end = u32::try_from(len.min(1)).unwrap_or(1);
    diagnostic_progress(
        code,
        &message.chars().take(720).collect::<String>(),
        0,
        end,
        false,
        progress_milli,
    )
}

pub(super) fn cleanup_rust_oracle(rs_path: &Path, exe_path: &Path, dir: &Path, stem: &str) {
    for path in [
        rs_path.to_path_buf(),
        exe_path.to_path_buf(),
        dir.join("meta").join(format!("{stem}.rmeta")),
        dir.join(format!("{stem}.meta.stdout")),
        dir.join(format!("{stem}.meta.stderr")),
        dir.join(format!("{stem}.compile.stdout")),
        dir.join(format!("{stem}.compile.stderr")),
        dir.join(format!("{stem}.run.stdout")),
        dir.join(format!("{stem}.run.stderr")),
    ] {
        let _ = crate::safety_guard::safe_remove_file(&path);
    }
}
