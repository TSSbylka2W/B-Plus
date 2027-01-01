use super::RepoConfig;
use crate::verify_pool_types::CodeLanguage;
use std::fmt::Write as _;

const SIX_MODULE_PROMPT: &str = "\
module base_ops: add(a: i64, b: i64) -> i64: return a + b, inc(a: i64) -> i64: return a + 1
module mask_ops: mask_and(a: i64, b: i64) -> i64: return a & b, mask_or(a: i64, b: i64) -> i64: return a | b
module shift_ops: shift_left(a: i64) -> i64: return a << 1, shift_right(a: i64) -> i64: return a >> 1
module mix_ops: mix_two(a: i64, b: i64) -> i64: return a ^ b, mix_scaled(a: i64, b: i64) -> i64: return a * 2 + b
module chain_ops: chain_reset(a: i64) -> i64: return a & 255, chain_step(a: i64, b: i64) -> i64: return a + b + 1
module top_ops: top_entry(a: i64, b: i64) -> i64: return add(a, b), top_finish(a: i64) -> i64: return a ^ 1 depends on base_ops";

fn temp_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("bpc-repo-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::create_dir_all(root.join(".bpc"));
    root
}

#[test]
fn synthesizes_linked_six_module_rust_repo() {
    let root = temp_root("rust");
    let config = RepoConfig {
        language: CodeLanguage::Rust,
        batch: 1,
        iterations: 1,
        max_files: 12,
    };
    let result = super::run_repo_synth(&root, SIX_MODULE_PROMPT, &config);
    assert!(result.is_ok());
    let Ok(report) = result else {
        return;
    };
    assert_eq!(report.modules, 6);
    assert_eq!(report.passed, 6, "{:?}", report.files);
    assert_eq!(report.failed, 0);
    assert!(report.vault_nodes > 0);
    assert!(root.join("src").join("lib.rs").exists());
    assert!(root.join("Cargo.toml").exists());
    let linked = report
        .files
        .iter()
        .find(|item| item.module == "top_ops")
        .is_some_and(|item| {
            item.references
                .iter()
                .any(|line| line.contains("base_ops::add"))
        });
    assert!(linked, "{:?}", report.files);
    let vault = bpc_vault::load_index(&root);
    assert!(vault.is_ok());
    if let Ok(vault) = vault {
        assert!(
            vault
                .nodes
                .iter()
                .any(|node| node.id.starts_with("mem-repo-"))
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn rejects_dependency_cycles_and_excess_modules() {
    let root = temp_root("reject");
    let cyclic = "module a: first() -> i64: return 1 depends on b\nmodule b: second() -> i64: return 2 depends on a";
    let config = RepoConfig::default();
    let error = super::run_repo_synth(&root, cyclic, &config);
    assert!(error.is_err());
    let single = "module a: first() -> i64: return 1";
    let limited = RepoConfig {
        max_files: 0,
        ..config
    };
    assert!(super::run_repo_synth(&root, single, &limited).is_err());
    let _ = std::fs::remove_dir_all(&root);
}

fn workspace_prompt(crates: usize, files_per_crate: usize, linked: bool) -> String {
    let mut prompt = String::new();
    for crate_index in 0..crates {
        let _ = writeln!(prompt, "crate c{crate_index}_ops:");
        for file_index in 0..files_per_crate {
            let crate_prefix = format!("c{crate_index}");
            let module = format!("{crate_prefix}_m{file_index}");
            let function = format!("f_{crate_index}_{file_index}");
            if linked && crate_index == 1 && file_index == 0 {
                let _ = writeln!(
                    prompt,
                    "module {module}: {function}(x: i64) -> i64: return f_0_0(x) depends on c0_m0"
                );
            } else {
                let _ = writeln!(
                    prompt,
                    "module {module}: {function}(x: i64) -> i64: return x + {}",
                    file_index + 1
                );
            }
        }
    }
    prompt
}

#[test]
fn validates_multi_crate_workspace_shape() {
    let dag =
        crate::project_dag::decompose_task(&workspace_prompt(4, 4, false), CodeLanguage::Rust);
    assert!(dag.workspace);
    assert_eq!(dag.modules.len(), 16);
    assert!(dag.validate().is_empty(), "{:?}", dag.validate());
    let small = crate::project_dag::decompose_task(
        "crate a_ops:\nmodule a: f() -> i64: return 1\ncrate b_ops:\nmodule b: g() -> i64: return 2",
        CodeLanguage::Rust,
    );
    let errors = small.validate();
    assert!(errors.iter().any(|item| item.contains("workspace crates")));
    assert!(errors.iter().any(|item| item.contains("crate a_ops files")));
}

#[test]
fn writes_workspace_manifests_and_indexes_contracts() {
    let root = temp_root("workspace_layout");
    let prompt = workspace_prompt(4, 4, true);
    let dag = crate::project_dag::decompose_task(&prompt, CodeLanguage::Rust);
    assert!(dag.validate().is_empty(), "{:?}", dag.validate());
    assert!(dag.write_files(&root).is_ok());
    assert!(crate::repo_workspace::write_manifests(&root, &dag).is_ok());
    let contracts = crate::repo_workspace::index_contracts(&root, &dag);
    assert_eq!(contracts, 16);
    let root_manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
    assert!(root_manifest.contains("\"crates/c0_ops\""));
    assert!(root_manifest.contains("\"crates/c3_ops\""));
    let crate_manifest =
        std::fs::read_to_string(root.join("crates/c1_ops/Cargo.toml")).unwrap_or_default();
    assert!(crate_manifest.contains("c0_ops = { path = \"../c0_ops\" }"));
    let vault = bpc_vault::load_index(&root);
    assert!(vault.is_ok());
    if let Ok(vault) = vault {
        let contracts = vault
            .nodes
            .iter()
            .filter(|node| node.id.starts_with("mem-contract-"))
            .count();
        assert_eq!(contracts, 16);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn synthesizes_sixteen_file_four_crate_workspace() {
    let root = temp_root("workspace_synth");
    let prompt = workspace_prompt(4, 4, true);
    let config = RepoConfig {
        language: CodeLanguage::Rust,
        batch: 1,
        iterations: 1,
        max_files: 64,
    };
    let result = super::run_repo_synth(&root, &prompt, &config);
    assert!(result.is_ok(), "{result:?}");
    let Ok(report) = result else {
        return;
    };
    assert_eq!(report.crates, 4);
    assert_eq!(report.modules, 16);
    assert_eq!(report.passed, 16, "{:?}", report.files);
    assert_eq!(report.failed, 0);
    assert_eq!(report.contracts, 16);
    assert!(root.join("crates/c0_ops/src/c0_m0.rs").exists());
    assert!(root.join("crates/c3_ops/Cargo.toml").exists());
    let linked = report
        .files
        .iter()
        .find(|item| item.module == "c1_m0")
        .is_some_and(|item| {
            item.references
                .iter()
                .any(|line| line.contains("c0_ops::c0_m0"))
        });
    assert!(linked, "{:?}", report.files);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn verifies_bplus_repo_modules() {
    let root = temp_root("bplus");
    let prompt = "module math_ops: add_pair(a: i64, b: i64) -> i64: return a + b\nmodule bit_ops: low_bit(a: i64) -> i64: return a & 1";
    let config = RepoConfig {
        language: CodeLanguage::BPlus,
        batch: 1,
        iterations: 1,
        max_files: 12,
    };
    let result = super::run_repo_synth(&root, prompt, &config);
    assert!(result.is_ok());
    let Ok(report) = result else {
        return;
    };
    assert_eq!(report.modules, 2);
    assert_eq!(report.passed, 2, "{:?}", report.files);
    assert!(root.join("src").join("math_ops.bplus").exists());
    let _ = std::fs::remove_dir_all(&root);
}
