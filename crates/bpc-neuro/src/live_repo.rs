use crate::live::{LiveConfig, LiveReport};
use crate::project_dag::decompose_task;
use crate::repo_synth::{RepoConfig, run_repo_synth};
use crate::verify_pool_types::CodeLanguage;
use bpc_vault::{QueryOptions, Vault, load_index, query};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultRepoTask {
    pub node_id: String,
    pub prompt: String,
}

fn module_lines(body: &str) -> usize {
    body.lines()
        .filter(|line| {
            let trimmed = line.trim_start().to_ascii_lowercase();
            trimmed.starts_with("module ") || trimmed.starts_with("модуль ")
        })
        .count()
}

fn candidate_ids(vault: &Vault, raw_query: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for node in &vault.nodes {
        let tagged = node.id.starts_with("mem-repo-task")
            || (node.tags.iter().any(|tag| tag == "repo")
                && node.tags.iter().any(|tag| tag == "task"));
        if tagged {
            ids.push(node.id.clone());
        }
    }
    for node in &vault.nodes {
        if !ids.iter().any(|id| id == &node.id) && module_lines(&node.body) >= 2 {
            ids.push(node.id.clone());
        }
    }
    let slice = query(
        vault,
        raw_query,
        QueryOptions {
            layers: 127,
            budget: 1200,
        },
    );
    for id in slice.selected {
        if !ids.iter().any(|existing| existing == &id) {
            ids.push(id);
        }
    }
    ids
}

pub fn find_repo_task(root: &Path, raw_query: &str) -> Option<VaultRepoTask> {
    let vault = load_index(root).ok()?;
    for id in candidate_ids(&vault, raw_query) {
        let Some(node) = vault.nodes.iter().find(|node| node.id == id) else {
            continue;
        };
        if module_lines(&node.body) < 2 {
            continue;
        }
        let dag = decompose_task(&node.body, CodeLanguage::Rust);
        if dag.modules.len() >= 2 && dag.validate().is_empty() {
            return Some(VaultRepoTask {
                node_id: node.id.clone(),
                prompt: node.body.clone(),
            });
        }
    }
    None
}

fn backup_sandbox(sandbox: &Path, backup: &Path) -> std::io::Result<()> {
    if backup.exists() {
        fs::remove_dir_all(backup)?;
    }
    if sandbox.exists() {
        fs::rename(sandbox, backup)?;
    }
    Ok(())
}

fn rollback_sandbox(sandbox: &Path, backup: &Path) {
    let _ = fs::remove_dir_all(sandbox);
    if backup.exists() {
        let _ = fs::rename(backup, sandbox);
    }
}

fn repo_config(config: &LiveConfig) -> RepoConfig {
    RepoConfig {
        language: CodeLanguage::Rust,
        batch: config.repo_batch.max(1),
        iterations: config.repo_iterations.clamp(1, 8),
        max_files: 12,
    }
}

fn sandbox_paths(root: &Path) -> (PathBuf, PathBuf) {
    let base = root.join(".bpc").join("neuro_sandbox");
    (base.join("repo_live"), base.join("repo_live_bak"))
}

pub fn run_repo_cycle(root: &Path, config: &LiveConfig, report: &mut LiveReport) {
    let Some(task) = find_repo_task(root, &config.repo_query) else {
        return;
    };
    report.repo_runs = report.repo_runs.saturating_add(1);
    report.repo_task.clone_from(&task.node_id);
    let (sandbox, backup) = sandbox_paths(root);
    let _ = backup_sandbox(&sandbox, &backup);
    let _ = fs::remove_dir_all(&sandbox);
    let _ = fs::create_dir_all(&sandbox);
    let result = run_repo_synth(&sandbox, &task.prompt, &repo_config(config));
    match result {
        Ok(repo) => {
            report.repo_modules = repo.modules;
            report.repo_passed = repo.passed;
            report.repo_failed = repo.failed;
            report.repo_elapsed_ms = repo.elapsed_ms;
            if repo.modules > 0 && repo.failed == 0 && repo.passed == repo.modules {
                let _ = fs::remove_dir_all(&backup);
                if let Ok(update) = crate::vault_bridge_opt::record_repo(
                    root,
                    &task.node_id,
                    &task.prompt,
                    &repo,
                    &sandbox.to_string_lossy(),
                ) {
                    report.repo_vault_nodes = update.nodes;
                }
            } else {
                let diagnostics: Vec<String> = repo
                    .files
                    .iter()
                    .filter(|item| !item.success)
                    .map(|item| format!("{}: {}", item.module, item.diagnostics))
                    .collect();
                report.repo_error = diagnostics
                    .join(" | ")
                    .chars()
                    .take(400)
                    .collect();
                rollback_sandbox(&sandbox, &backup);
                report.repo_rollbacks = report.repo_rollbacks.saturating_add(1);
            }
        }
        Err(error) => {
            report.repo_error = error.to_string();
            report.repo_failed = report.repo_failed.saturating_add(1);
            rollback_sandbox(&sandbox, &backup);
            report.repo_rollbacks = report.repo_rollbacks.saturating_add(1);
        }
    }
}

#[cfg(test)]
#[path = "live_repo_tests.rs"]
mod tests;
