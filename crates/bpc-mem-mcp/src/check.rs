use crate::diagnostics::ingest_tool;
use crate::vault_io::vault_root;
use bpc_vault::workspace_root;
use std::process::Command;
use std::time::Instant;

const RAW_CAP: usize = 1800;

fn clip(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_owned();
    }
    let mut out: String = trimmed.chars().take(max_chars.saturating_sub(3)).collect();
    out.push_str("...");
    out
}

fn build_args(package: Option<&str>, test: bool) -> Vec<String> {
    let mut args = Vec::new();
    if cfg!(windows) {
        args.push("+stable-x86_64-pc-windows-gnu".to_owned());
    }
    if test {
        args.push("test".to_owned());
    } else {
        args.push("clippy".to_owned());
        args.push("--all-targets".to_owned());
    }
    match package.map(str::trim).filter(|value| !value.is_empty()) {
        Some("workspace") | None => args.push("--workspace".to_owned()),
        Some(name) => {
            args.push("-p".to_owned());
            args.push(name.to_owned());
        }
    }
    if !test {
        args.push("--".to_owned());
        args.push("-D".to_owned());
        args.push("warnings".to_owned());
    }
    args
}

fn tail_lines(text: &str, count: usize) -> String {
    let mut lines: Vec<&str> = text.lines().rev().take(count).collect();
    lines.reverse();
    lines.join("\n")
}

pub fn check_tool(package: Option<&str>, test: bool) -> Result<String, String> {
    let args = build_args(package, test);
    let root = vault_root();
    let directory = workspace_root(&root).unwrap_or(root);
    let started = Instant::now();
    let output = Command::new("cargo")
        .args(&args)
        .current_dir(&directory)
        .env("CARGO_TERM_COLOR", "never")
        .output()
        .map_err(|error| format!("cannot run cargo: {error}"))?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let label = if test { "test" } else { "clippy" };
    let command = format!("cargo {}", args.join(" "));
    let elapsed = started.elapsed().as_secs();
    if output.status.success() {
        return Ok(format!(
            "CHECK OK [{label}] `{command}` in {elapsed}s\n{}",
            tail_lines(&combined, 6)
        ));
    }
    let code = output
        .status
        .code()
        .map_or_else(|| "signal".to_owned(), |value| value.to_string());
    let diagnosis = ingest_tool(&combined, None, None)
        .unwrap_or_else(|error| format!("ingest skipped: {error}"));
    Err(format!(
        "CHECK FAILED [{label}] `{command}` exit {code} in {elapsed}s\n{diagnosis}\n\nRAW (clipped):\n{}",
        clip(&combined, RAW_CAP)
    ))
}

#[cfg(test)]
mod tests {
    use super::build_args;

    #[test]
    fn builds_windows_clippy_and_test_commands() {
        let clippy = build_args(Some("bpc-vault"), false);
        assert!(clippy.iter().any(|item| item == "clippy"));
        assert!(clippy.iter().any(|item| item == "bpc-vault"));
        assert!(clippy.iter().any(|item| item == "-D"));
        assert!(!clippy.iter().any(|item| item == "test"));
        if cfg!(windows) {
            assert!(
                clippy
                    .iter()
                    .any(|item| item == "+stable-x86_64-pc-windows-gnu")
            );
        }
        let test = build_args(None, true);
        assert!(test.iter().any(|item| item == "test"));
        assert!(test.iter().any(|item| item == "--workspace"));
        assert!(!test.iter().any(|item| item == "--all-targets"));
    }
}
