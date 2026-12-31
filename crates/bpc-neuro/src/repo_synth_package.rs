use std::fmt::Write as _;

use super::RepoFileResult;
use crate::project_dag::ProjectDag;
use crate::repo_synth_verify::{
    cargo_check_workspace, cargo_clippy_workspace, cargo_test_workspace, format_diagnostics,
};
use crate::verify_pool_types::CodeLanguage;
use std::path::Path;

fn fnv(text: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn mark_failed(files: &mut [RepoFileResult], message: &str) {
    for file in files {
        if file.success {
            file.success = false;
            file.diagnostics.clear();
            file.diagnostics.push_str(message);
        }
    }
}

fn save_package(root: &Path, prompt: &str, dag: &ProjectDag, files: &[RepoFileResult]) {
    if files.is_empty() {
        return;
    }
    let mut vault = bpc_vault::load_index(root).unwrap_or_else(|_| bpc_vault::build_vault(root));
    let id = format!("mem-repo-{:016x}", fnv(prompt));
    if vault.nodes.iter().any(|node| node.id == id) {
        return;
    }
    let mut body = format!(
        "repo package modules={} language={}\n{}\n",
        dag.modules.len(),
        dag.language.label(),
        prompt
    );
    for file in files {
        let _ = writeln!(body, "- {} -> {}", file.module, file.path);
    }
    let node = bpc_vault::Node::new(&id, 7, "RepoPackage", &["repo", "package", "synth"], &body);
    let _ = vault.insert(node);
    let _ = bpc_vault::write_index_file(
        &bpc_vault::default_index_path(root),
        &vault.to_bytes(),
    );
}

fn verify_full(root: &Path, dag: &ProjectDag, files: &mut [RepoFileResult]) {
    if dag.language != CodeLanguage::Rust {
        return;
    }
    if let Ok(diagnostics) = cargo_check_workspace(root)
        && !diagnostics.is_empty()
    {
        mark_failed(files, &format_diagnostics(&diagnostics));
        return;
    }
    if !files.iter().all(|file| file.success) {
        return;
    }
    if let Ok(diagnostics) = cargo_clippy_workspace(root)
        && !diagnostics.is_empty()
    {
        mark_failed(files, &format_diagnostics(&diagnostics));
        return;
    }
    if let Err(error) = cargo_test_workspace(root) {
        mark_failed(files, &error);
    }
}

pub fn finalize(
    root: &Path,
    prompt: &str,
    dag: &ProjectDag,
    files: &mut [RepoFileResult],
) -> usize {
    verify_full(root, dag, files);
    let _ = bpc_vault::sync_workspace(root);
    if files.iter().all(|file| file.success) {
        save_package(root, prompt, dag, files);
    }
    bpc_vault::sync_workspace(root).map_or(0, |(_, count)| count)
}
