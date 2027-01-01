use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_paths() -> (PathBuf, PathBuf, PathBuf) {
    let tick = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let base = std::env::var("BPC_BLOCKWISE_DIR")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = base.join(format!(
        "bpc-block-{}-{}",
        std::process::id(),
        tick
    ));
    let source = dir.join("probe.rs");
    let metadata = dir.join("probe.rmeta");
    (dir, source, metadata)
}

fn diagnostics_summary(stderr: &str) -> String {
    let mut lines = Vec::new();
    for line in stderr.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("error") || trimmed.starts_with("-->") {
            lines.push(trimmed.chars().take(180).collect::<String>());
        }
        if lines.len() >= 6 {
            break;
        }
    }
    if lines.is_empty() {
        stderr.chars().take(400).collect()
    } else {
        lines.join(" | ")
    }
}

pub(super) fn check_source(source: &str) -> (bool, String) {
    let (dir, source_path, metadata) = temp_paths();
    if std::fs::create_dir_all(&dir).is_err() {
        return (false, "blockwise temp dir failed".to_owned());
    }
    if std::fs::write(&source_path, source).is_err() {
        let _ = std::fs::remove_dir_all(&dir);
        return (false, "blockwise source write failed".to_owned());
    }
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let output = Command::new(rustc)
        .arg("--edition=2021")
        .arg("--crate-type=lib")
        .arg("--emit=metadata")
        .arg("-o")
        .arg(&metadata)
        .arg(&source_path)
        .output();
    let _ = std::fs::remove_dir_all(&dir);
    match output {
        Ok(result) if result.status.success() => (true, String::new()),
        Ok(result) => {
            let stderr = String::from_utf8_lossy(&result.stderr);
            (false, diagnostics_summary(&stderr))
        }
        Err(error) => (false, format!("rustc failed to start: {error}")),
    }
}

pub(super) fn elapsed_ms(start: std::time::Instant) -> u64 {
    u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
}
