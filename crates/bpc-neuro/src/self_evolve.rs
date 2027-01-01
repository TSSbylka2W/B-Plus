use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, Debug, Default)]
pub struct PromotionEvidence {
    pub workspace_tests_passed: bool,
    pub clippy_warnings: usize,
    pub benchmark_before: i64,
    pub benchmark_after: i64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PromotionDecision {
    pub promote: bool,
    pub reasons: Vec<String>,
}

pub fn evaluate_promotion(evidence: PromotionEvidence) -> PromotionDecision {
    let mut reasons = Vec::new();
    if !evidence.workspace_tests_passed {
        reasons.push("workspace tests did not pass 100%".to_owned());
    }
    if evidence.clippy_warnings != 0 {
        reasons.push(format!("clippy warnings: {}", evidence.clippy_warnings));
    }
    if evidence.benchmark_after <= evidence.benchmark_before {
        reasons.push("no real benchmark improvement".to_owned());
    }
    PromotionDecision {
        promote: reasons.is_empty(),
        reasons,
    }
}

fn run_tool(dir: &Path, program: &str, args: &[&str]) -> (bool, String) {
    match Command::new(program).args(args).current_dir(dir).output() {
        Ok(output) => (
            output.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        ),
        Err(error) => (false, error.to_string()),
    }
}

pub fn run_workspace_tests(dir: &Path) -> bool {
    run_tool(dir, "cargo", &["test", "--workspace"]).0
}

pub fn run_clippy_warnings(dir: &Path) -> usize {
    let (ok, output) = run_tool(
        dir,
        "cargo",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    );
    if ok {
        return 0;
    }
    output
        .lines()
        .filter(|line| line.contains("warning:"))
        .count()
        .max(1)
}

fn skip_copy(name: &str) -> bool {
    matches!(name, "target" | ".git" | ".bpc" | "node_modules" | "docs")
}

fn copy_tree(source: &Path, target: &Path) -> Result<(), String> {
    fs::create_dir_all(target)
        .map_err(|error| format!("cannot create `{}`: {error}", target.display()))?;
    let entries = fs::read_dir(source)
        .map_err(|error| format!("cannot list `{}`: {error}", source.display()))?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if skip_copy(&name) {
            continue;
        }
        let from = entry.path();
        let to = target.join(&name);
        if from.is_dir() {
            copy_tree(&from, &to)?;
        } else {
            fs::copy(&from, &to)
                .map_err(|error| format!("cannot copy `{}`: {error}", from.display()))?;
        }
    }
    Ok(())
}

pub fn create_workspace_copy(root: &Path) -> Result<PathBuf, String> {
    let sandbox = crate::safety_guard::create_sandbox("self-evolve")?;
    copy_tree(root, &sandbox)?;
    Ok(sandbox)
}

pub fn experiment_in_sandbox(root: &Path, relative: &str, source: &str) -> Result<PathBuf, String> {
    let sandbox = create_workspace_copy(root)?;
    let target = sandbox.join(relative);
    crate::safety_guard::guard_write(&sandbox, &target, source)?;
    Ok(sandbox)
}

pub fn promote_patch(
    root: &Path,
    sandbox: &Path,
    relative: &str,
    evidence: PromotionEvidence,
) -> Result<bool, String> {
    let decision = evaluate_promotion(evidence);
    if !decision.promote {
        return Ok(false);
    }
    let relative_path = Path::new(relative);
    if relative_path.is_absolute()
        || relative_path
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err(format!("unsafe promotion path `{relative}`"));
    }
    let source_path = sandbox.join(relative);
    let text = fs::read_to_string(&source_path).map_err(|error| {
        format!(
            "cannot read sandbox file `{}`: {error}",
            source_path.display()
        )
    })?;
    let target = root.join(relative);
    crate::safety_guard::guard_write(root, &target, &text)?;
    Ok(true)
}

pub fn rebuild_cli(dir: &Path) -> Result<(), String> {
    let (ok, output) = run_tool(dir, "cargo", &["build", "-p", "bpc-cli", "--release"]);
    if ok {
        Ok(())
    } else {
        let text: String = output.trim().chars().take(300).collect();
        Err(format!("rebuild failed: {text}"))
    }
}

pub fn promote_and_rebuild_with<F>(
    root: &Path,
    sandbox: &Path,
    relative: &str,
    evidence: PromotionEvidence,
    rebuild: F,
) -> Result<bool, String>
where
    F: FnOnce(&Path) -> Result<(), String>,
{
    if !promote_patch(root, sandbox, relative, evidence)? {
        return Ok(false);
    }
    rebuild(root)?;
    Ok(true)
}

pub fn promote_and_rebuild(
    root: &Path,
    sandbox: &Path,
    relative: &str,
    evidence: PromotionEvidence,
) -> Result<bool, String> {
    promote_and_rebuild_with(root, sandbox, relative, evidence, rebuild_cli)
}

#[cfg(test)]
#[path = "self_evolve_tests.rs"]
mod tests;
