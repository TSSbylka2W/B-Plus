use std::fmt::Write as _;

use crate::neuro_agent::AgentTask;
use crate::oracle_test_output::{parse_rust_test_output, rust_failure_message, rust_progress};
use crate::oracle_tests::rust_test_module;
use crate::rust_oracle_json::parse_rustc_json;
use crate::verify_pool_types::{VerifyDiagnostic, diagnostic_item, diagnostic_progress};
use std::collections::HashMap;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

static ORACLE_ID: AtomicU64 = AtomicU64::new(1);

fn oracle_cache() -> &'static Mutex<HashMap<u64, Vec<VerifyDiagnostic>>> {
    static CACHE: OnceLock<Mutex<HashMap<u64, Vec<VerifyDiagnostic>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cache_key(text: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}
const COMPILE_TIMEOUT: Duration = Duration::from_secs(30);
const TEST_TIMEOUT: Duration = Duration::from_secs(10);

fn oracle_dir() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("BPC_NEURO_ORACLE_DIR") {
        let dir = PathBuf::from(path);
        if fs::create_dir_all(&dir).is_ok() {
            return Some(dir);
        }
    }
    if let Some(dir) = crate::sandbox_tmp::sandbox_subdir("bpc-neuro-oracle") {
        return Some(dir);
    }
    let target = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("target")
        .join("neuro_oracle");
    if fs::create_dir_all(&target).is_ok() {
        return Some(target);
    }
    let fallback = std::env::temp_dir().join("bpc-neuro-oracle");
    fs::create_dir_all(&fallback).ok()?;
    Some(fallback)
}

fn error_diagnostic(code: &str, message: &str, len: usize) -> VerifyDiagnostic {
    let end = u32::try_from(len.min(1)).unwrap_or(1);
    diagnostic_item(code, &message.chars().take(240).collect::<String>(), 0, end, false)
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

fn compile_rust(
    source_len: usize,
    stem: &str,
    rs_path: &Path,
    exe_path: &Path,
    dir: &Path,
) -> (Vec<VerifyDiagnostic>, bool) {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let mut compile = Command::new(rustc);
    compile
        .arg("--edition=2021")
        .arg("--test")
        .arg("--error-format=json")
        .arg("--crate-name")
        .arg(format!("bpc_oracle_{stem}"))
        .arg(rs_path)
        .arg("-o")
        .arg(exe_path);
    let compiled = run_capture(&mut compile, COMPILE_TIMEOUT, dir, &format!("{stem}.compile"));
    match compiled {
        Ok(captured) if captured.success => (Vec::new(), true),
        Ok(captured) => {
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
            (items, false)
        }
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

fn execute_rust(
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
            Some(progress_diagnostic(code, &message, source_len, rust_progress(&summary)))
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

fn cleanup_rust_oracle(rs_path: &Path, exe_path: &Path, dir: &Path, stem: &str) {
    for path in [
        rs_path.to_path_buf(),
        exe_path.to_path_buf(),
        dir.join(format!("{stem}.compile.stdout")),
        dir.join(format!("{stem}.compile.stderr")),
        dir.join(format!("{stem}.run.stdout")),
        dir.join(format!("{stem}.run.stderr")),
    ] {
        let _ = crate::safety_guard::safe_remove_file(&path);
    }
}

pub fn verify_rust_oracle(task: &AgentTask, source: &str) -> Vec<VerifyDiagnostic> {
    let Some(tests) = rust_test_module(task) else {
        return vec![error_diagnostic(
            "E-ORACLE-TEST",
            "no explicit test and signature cannot be auto-tested",
            source.len(),
        )];
    };
    if let Some(diag) = crate::verify_rust::check_rust_syntax(source).into_iter().next() {
        return vec![diag];
    }
    let Some(dir) = oracle_dir() else {
        return vec![error_diagnostic(
            "E-ORACLE-IO",
            "cannot create rust oracle directory",
            source.len(),
        )];
    };
    let id = ORACLE_ID.fetch_add(1, Ordering::Relaxed);
    let stem = format!("rust_{}_{id}", std::process::id());
    let rs_path = dir.join(format!("{stem}.rs"));
    let exe_path = dir.join(format!("{stem}{}", std::env::consts::EXE_SUFFIX));
    let combined = format!("{source}\n{tests}\n");
    let key = cache_key(&format!("{:?}\n{combined}", task.quality));
    if let Ok(guard) = oracle_cache().lock()
        && let Some(hit) = guard.get(&key)
    {
        return hit.clone();
    }
    if let Err(error) = fs::write(&rs_path, combined.as_bytes()) {
        return vec![error_diagnostic(
            "E-ORACLE-IO",
            &format!("cannot write rust oracle source: {error}"),
            source.len(),
        )];
    }
    let (mut diagnostics, compiled) =
        compile_rust(source.len(), &stem, &rs_path, &exe_path, &dir);
    let mut failed = !compiled;
    if !failed && let Some(diag) = execute_rust(&exe_path, &rs_path, &dir, &stem, source.len()) {
        failed = true;
        diagnostics.push(diag);
    }
    if !failed {
        let quality = crate::verify_rust_quality::verify_rust_quality(task, source);
        if !quality.is_empty() {
            failed = true;
            diagnostics.extend(quality);
        }
    }
    if failed {
        cleanup_rust_oracle(&rs_path, &exe_path, &dir, &stem);
    }
    if let Ok(mut guard) = oracle_cache().lock() {
        guard.insert(key, diagnostics.clone());
    }
    diagnostics
}
