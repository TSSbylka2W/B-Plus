use crate::rust_oracle_json::{WorkspaceDiagnostic, parse_workspace_json};
use std::path::Path;
use std::process::Command;

pub fn cargo_check_workspace(root: &Path) -> Result<Vec<WorkspaceDiagnostic>, String> {
    let mut command = Command::new("cargo");
    command
        .arg("check")
        .arg("--quiet")
        .arg("--message-format=json")
        .arg("--offline")
        .current_dir(root);
    if let Some(target) = crate::sandbox_tmp::cargo_target_dir() {
        command.env("CARGO_TARGET_DIR", target);
    }
    let output = command
        .output()
        .map_err(|error| format!("cannot run cargo check: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let diagnostics = parse_workspace_json(&stdout);
    if output.status.success() || !diagnostics.is_empty() {
        Ok(diagnostics)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let text: String = stderr.trim().chars().take(200).collect();
        Err(format!("cargo check failed: {text}"))
    }
}

pub fn cargo_clippy_workspace(root: &Path) -> Result<Vec<WorkspaceDiagnostic>, String> {
    let mut command = Command::new("cargo");
    command
        .arg("clippy")
        .arg("--quiet")
        .arg("--message-format=json")
        .arg("--offline")
        .arg("--")
        .arg("-D")
        .arg("warnings")
        .current_dir(root);
    if let Some(target) = crate::sandbox_tmp::cargo_target_dir() {
        command.env("CARGO_TARGET_DIR", target);
    }
    let output = command
        .output()
        .map_err(|error| format!("cannot run cargo clippy: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let diagnostics = parse_workspace_json(&stdout);
    if output.status.success() || !diagnostics.is_empty() {
        Ok(diagnostics)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let text: String = stderr.trim().chars().take(200).collect();
        Err(format!("cargo clippy failed: {text}"))
    }
}

pub fn cargo_test_workspace(root: &Path) -> Result<(), String> {
    let mut command = Command::new("cargo");
    command
        .arg("test")
        .arg("--quiet")
        .arg("--offline")
        .current_dir(root);
    if let Some(target) = crate::sandbox_tmp::cargo_target_dir() {
        command.env("CARGO_TARGET_DIR", target);
    }
    let output = command
        .output()
        .map_err(|error| format!("cannot run cargo test: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let text: String = stderr.trim().chars().take(200).collect();
        Err(format!("cargo test failed: {text}"))
    }
}

pub fn diagnostics_for(
    diagnostics: &[WorkspaceDiagnostic],
    path: &str,
) -> Vec<WorkspaceDiagnostic> {
    let normalized = path.replace('\\', "/");
    diagnostics
        .iter()
        .filter(|item| {
            let file = item.file.replace('\\', "/");
            file == normalized || file.ends_with(&format!("/{normalized}"))
        })
        .cloned()
        .collect()
}

pub fn format_diagnostics(items: &[WorkspaceDiagnostic]) -> String {
    items
        .iter()
        .take(8)
        .map(|item| {
            format!(
                "{}:{}: {} {}",
                item.file, item.line, item.code, item.message
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

pub fn bplus_check_file(path: &str, source: &str) -> Vec<String> {
    crate::verify_bplus::verify_bplus(path, source)
        .into_iter()
        .take(8)
        .map(|item| format!("{path}:{}: {}", item.start, item.message))
        .collect()
}
