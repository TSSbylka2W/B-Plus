use std::fmt::Write as _;

use crate::project_dag::ProjectDag;
use crate::verify_pool_types::CodeLanguage;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const MIN_WORKSPACE_CRATES: usize = 4;
pub const MAX_WORKSPACE_CRATES: usize = 8;
pub const MIN_CRATE_FILES: usize = 4;
pub const MAX_CRATE_FILES: usize = 8;
pub const MIN_WORKSPACE_FILES: usize = 16;
pub const MAX_WORKSPACE_FILES: usize = 64;

fn fnv(text: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn write_guarded(root: &Path, relative: &str, source: &str) -> Result<(), String> {
    crate::safety_guard::guard_write(root, &root.join(relative), source)
}

fn crate_map(dag: &ProjectDag) -> BTreeMap<String, Vec<&crate::project_dag::ModuleNode>> {
    let mut out: BTreeMap<String, Vec<&crate::project_dag::ModuleNode>> = BTreeMap::new();
    for node in &dag.modules {
        out.entry(node.crate_name.clone()).or_default().push(node);
    }
    out
}

fn crate_dependencies(dag: &ProjectDag) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for node in &dag.modules {
        out.entry(node.crate_name.clone()).or_default();
    }
    for node in &dag.modules {
        for dep in &node.dependencies {
            let Some(target) = dag.modules.iter().find(|item| &item.name == dep) else {
                continue;
            };
            if target.crate_name != node.crate_name {
                out.entry(node.crate_name.clone())
                    .or_default()
                    .insert(target.crate_name.clone());
            }
        }
    }
    out.into_iter()
        .map(|(name, deps)| (name, deps.into_iter().collect()))
        .collect()
}

fn crate_cycle(
    name: &str,
    deps: &BTreeMap<String, Vec<String>>,
    visiting: &mut Vec<String>,
    visited: &mut Vec<String>,
) -> bool {
    if visiting.iter().any(|item| item == name) {
        return true;
    }
    if visited.iter().any(|item| item == name) {
        return false;
    }
    visiting.push(name.to_owned());
    for dep in deps.get(name).into_iter().flatten() {
        if crate_cycle(dep, deps, visiting, visited) {
            return true;
        }
    }
    visiting.retain(|item| item != name);
    visited.push(name.to_owned());
    false
}

pub fn crate_names(dag: &ProjectDag) -> Vec<String> {
    crate_map(dag)
        .into_keys()
        .filter(|name| !name.is_empty())
        .collect()
}

pub fn validate_workspace(dag: &ProjectDag) -> Vec<String> {
    let mut errors = Vec::new();
    if dag.language != CodeLanguage::Rust {
        errors.push("multi-crate workspace requires rust language".to_owned());
    }
    let crates = crate_map(dag);
    if crates.contains_key("") {
        errors.push("workspace module missing crate name".to_owned());
    }
    if crates.len() < MIN_WORKSPACE_CRATES || crates.len() > MAX_WORKSPACE_CRATES {
        errors.push(format!(
            "workspace crates {} outside {MIN_WORKSPACE_CRATES}..={MAX_WORKSPACE_CRATES}",
            crates.len()
        ));
    }
    if dag.modules.len() < MIN_WORKSPACE_FILES || dag.modules.len() > MAX_WORKSPACE_FILES {
        errors.push(format!(
            "workspace files {} outside {MIN_WORKSPACE_FILES}..={MAX_WORKSPACE_FILES}",
            dag.modules.len()
        ));
    }
    for (name, modules) in &crates {
        if name.is_empty() {
            continue;
        }
        if modules.len() < MIN_CRATE_FILES || modules.len() > MAX_CRATE_FILES {
            errors.push(format!(
                "crate {name} files {} outside {MIN_CRATE_FILES}..={MAX_CRATE_FILES}",
                modules.len()
            ));
        }
        for node in modules {
            let prefix = format!("crates/{name}/src/");
            if !node.path.starts_with(&prefix) {
                errors.push(format!(
                    "crate {name} module {} path {} outside {prefix}",
                    node.name, node.path
                ));
            }
        }
    }
    let deps = crate_dependencies(dag);
    let mut visiting = Vec::new();
    let mut visited = Vec::new();
    for name in crates.keys() {
        if name.is_empty() {
            continue;
        }
        if crate_cycle(name, &deps, &mut visiting, &mut visited) {
            errors.push(format!("crate dependency cycle involving {name}"));
        }
    }
    errors
}

fn workspace_manifest(crates: &[String]) -> String {
    let members: Vec<String> = crates
        .iter()
        .map(|name| format!("    \"crates/{name}\""))
        .collect();
    format!(
        "[workspace]\nmembers = [\n{}\n]\nresolver = \"2\"\n",
        members.join(",\n")
    )
}

fn crate_manifest(name: &str, deps: &[String]) -> String {
    let mut out = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[dependencies]\n"
    );
    for dep in deps {
        let _ = writeln!(out, "{dep} = {{ path = \"../{dep}\" }}");
    }
    out
}

fn crate_lib(dag: &ProjectDag, crate_name: &str) -> String {
    let mut out = String::new();
    for module in dag.topological_order() {
        let Some(node) = dag.modules.iter().find(|item| item.name == module) else {
            continue;
        };
        if node.crate_name == crate_name {
            out.push_str("pub mod ");
            out.push_str(&node.name);
            out.push_str(";\n");
        }
    }
    out
}

fn write_workspace_manifests(root: &Path, dag: &ProjectDag) -> Result<(), String> {
    let crates: Vec<String> = crate_map(dag)
        .into_keys()
        .filter(|name| !name.is_empty())
        .collect();
    write_guarded(root, "Cargo.toml", &workspace_manifest(&crates))?;
    let deps = crate_dependencies(dag);
    for name in &crates {
        let manifest = crate_manifest(name, deps.get(name).map_or(&[], Vec::as_slice));
        write_guarded(root, &format!("crates/{name}/Cargo.toml"), &manifest)?;
        let lib = crate_lib(dag, name);
        write_guarded(root, &format!("crates/{name}/src/lib.rs"), &lib)?;
    }
    Ok(())
}

fn write_flat_manifests(root: &Path, dag: &ProjectDag) -> Result<(), String> {
    let manifest = "[package]\nname = \"repo_synth\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n";
    write_guarded(root, "Cargo.toml", manifest)?;
    let mut lib = String::new();
    for name in dag.topological_order() {
        lib.push_str("pub mod ");
        lib.push_str(&name);
        lib.push_str(";\n");
    }
    write_guarded(root, "src/lib.rs", &lib)
}

pub fn write_manifests(root: &Path, dag: &ProjectDag) -> Result<(), String> {
    if dag.workspace {
        write_workspace_manifests(root, dag)
    } else {
        write_flat_manifests(root, dag)
    }
}

pub fn index_contracts(root: &Path, dag: &ProjectDag) -> usize {
    if dag.modules.is_empty() {
        return 0;
    }
    let mut vault = bpc_vault::load_index(root).unwrap_or_else(|_| bpc_vault::build_vault(root));
    let mut inserted = 0_usize;
    for (path, skeleton) in dag.scaffold_files() {
        let Some(node) = dag.modules.iter().find(|item| item.path == path) else {
            continue;
        };
        let signature_text: Vec<String> = node
            .functions
            .iter()
            .map(|item| item.name.clone())
            .collect();
        let id = format!(
            "mem-contract-{:016x}",
            fnv(&format!(
                "{}:{}:{}",
                node.crate_name,
                node.name,
                signature_text.join(",")
            ))
        );
        if vault.nodes.iter().any(|item| item.id == id) {
            continue;
        }
        let body = format!(
            "contract crate={} module={} path={} functions={} workspace={}\n{}",
            node.crate_name,
            node.name,
            node.path,
            signature_text.join(","),
            dag.workspace,
            skeleton
        );
        let node = bpc_vault::Node::new(
            &id,
            7,
            "RepoContract",
            &["repo", "contract", "skeleton"],
            &body,
        );
        if vault.insert(node) {
            inserted = inserted.saturating_add(1);
        }
    }
    let _ = bpc_vault::write_index_file(&bpc_vault::default_index_path(root), &vault.to_bytes());
    inserted
}
