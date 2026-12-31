use crate::verify_pool_types::{VerifyDiagnostic, diagnostic_item};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static CARGO_CALLS: AtomicUsize = AtomicUsize::new(0);

pub fn cargo_check_calls() -> usize {
    CARGO_CALLS.load(Ordering::Relaxed)
}

fn find_span(line: &str) -> Option<(u32, u32, String)> {
    let mut code = String::from("E-RUST");
    if let Some(pos) = line.find("\"code\":{\"code\":\"") {
        let rest = &line[pos + 16..];
        if let Some(end) = rest.find('"') {
            code.clear();
            code.push_str(&rest[..end]);
        }
    }
    let start = field_u32(line, "\"byte_start\":")?;
    let end = field_u32(line, "\"byte_end\":").unwrap_or(start);
    Some((start, end, code))
}

fn field_u32(line: &str, key: &str) -> Option<u32> {
    let pos = line.find(key)?;
    let rest = &line[pos + key.len()..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse::<u32>().ok()
}

fn field_message(line: &str) -> String {
    let Some(pos) = line.find("\"message\":\"") else {
        return "rustc error".to_owned();
    };
    let rest = &line[pos + 11..];
    let mut out = String::new();
    let mut escaped = false;
    for ch in rest.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            break;
        } else {
            out.push(ch);
        }
    }
    out.chars().take(160).collect()
}

fn parse_cargo_json(stdout: &str) -> Vec<VerifyDiagnostic> {
    let mut out = Vec::new();
    for line in stdout.lines() {
        if !line.contains("\"reason\":\"compiler-message\"")
            || !line.contains("\"level\":\"error\"")
        {
            continue;
        }
        let Some((start, end, code)) = find_span(line) else {
            continue;
        };
        let raw = field_message(line);
        let message = if raw == "mismatched types" {
            crate::rust_oracle_json::unexpected_types(line)
                .map_or(raw, |label| format!("mismatched types: {label}"))
        } else {
            raw
        };
        out.push(diagnostic_item(&code, &message, start, end, false));
        if out.len() >= 32 {
            break;
        }
    }
    out
}

fn temp_project(source: &str) -> Option<PathBuf> {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let dir = crate::sandbox_tmp::sandbox_root()
        .join(format!("bpc-neuro-verify-{}-{id}", std::process::id()));
    fs::create_dir_all(dir.join("src")).ok()?;
    fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"candidate\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .ok()?;
    fs::write(dir.join("src").join("lib.rs"), source).ok()?;
    Some(dir)
}

fn run_manifest_cargo(
    source: &str,
    tool: &str,
    extra_args: &[&str],
) -> Result<Vec<VerifyDiagnostic>, String> {
    CARGO_CALLS.fetch_add(1, Ordering::Relaxed);
    let Some(dir) = temp_project(source) else {
        return Err("cannot create rust verify project".to_owned());
    };
    let mut command = Command::new("cargo");
    command
        .arg(tool)
        .arg("--quiet")
        .arg("--message-format=json")
        .arg("--offline")
        .args(extra_args)
        .current_dir(&dir);
    if let Some(target) = crate::sandbox_tmp::cargo_target_dir() {
        command.env("CARGO_TARGET_DIR", target);
    }
    let output = command.output();
    let _ = crate::safety_guard::safe_remove_dir_all(&dir);
    match output {
        Ok(result) => {
            let diagnostics = parse_cargo_json(&String::from_utf8_lossy(&result.stdout));
            if result.status.success() || !diagnostics.is_empty() {
                Ok(diagnostics)
            } else {
                let stderr = String::from_utf8_lossy(&result.stderr);
                let message: String = stderr.trim().chars().take(160).collect();
                Err(format!("{tool} failed: {message}"))
            }
        }
        Err(error) => Err(format!("cannot run cargo {tool}: {error}")),
    }
}

pub fn cargo_check(
    source: &str,
    extra_flags: &[&str],
) -> Result<Vec<VerifyDiagnostic>, String> {
    run_manifest_cargo(source, "check", extra_flags)
}

pub fn cargo_clippy(source: &str) -> Result<Vec<VerifyDiagnostic>, String> {
    run_manifest_cargo(source, "clippy", &["--", "-D", "warnings"])
}
