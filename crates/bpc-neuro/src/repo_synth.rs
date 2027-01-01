use crate::brain_model::{BrainModel, BrainShape};
use crate::neuro_agent::run_agent_task_on_brain;
use crate::project_dag::{MAX_FILE_LINES, ModuleNode, ProjectDag, decompose_task};
use crate::repo_synth_context::build_task;
use crate::repo_synth_verify::{
    bplus_check_file, cargo_check_workspace, diagnostics_for, format_diagnostics,
};
use crate::verify_pool_types::CodeLanguage;
use crate::{NeuroError, Result};
use std::fs;
use std::path::Path;
use std::time::Instant;

#[path = "repo_synth_package.rs"]
mod package;
#[path = "repo_synth_parallel.rs"]
mod parallel;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepoConfig {
    pub language: CodeLanguage,
    pub batch: usize,
    pub iterations: usize,
    pub max_files: usize,
}

impl Default for RepoConfig {
    fn default() -> Self {
        Self {
            language: CodeLanguage::Rust,
            batch: 16,
            iterations: 3,
            max_files: 64,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RepoFileResult {
    pub module: String,
    pub path: String,
    pub functions: usize,
    pub success: bool,
    pub diagnostics: String,
    pub references: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepoReport {
    pub language: CodeLanguage,
    pub modules: usize,
    pub crates: usize,
    pub contracts: usize,
    pub passed: usize,
    pub failed: usize,
    pub vault_nodes: usize,
    pub elapsed_ms: u128,
    pub files: Vec<RepoFileResult>,
}

fn write_file(root: &Path, path: &str, source: &str) -> Result<()> {
    crate::safety_guard::guard_write(root, &root.join(path), source)
        .map_err(NeuroError::Model)
}

fn load_brain(root: &Path) -> Result<BrainModel> {
    BrainModel::load_for_root(root).or_else(|_| {
        let shape = BrainShape::for_neurons(64)?;
        BrainModel::new(shape)
    })
}

fn can_link(dag: &ProjectDag, node: &ModuleNode, other: &ModuleNode) -> bool {
    if !dag.workspace || node.crate_name == other.crate_name {
        return true;
    }
    node.dependencies.iter().any(|dep| dep == &other.name)
}

fn dep_imports(dag: &ProjectDag, node: &ModuleNode, source: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for other in &dag.modules {
        if other.name == node.name || !can_link(dag, node, other) {
            continue;
        }
        for function in &other.functions {
            let call = format!("{}(", function.name);
            if source.contains(&call) {
                let prefix = if dag.workspace && node.crate_name != other.crate_name {
                    other.crate_name.as_str()
                } else {
                    "crate"
                };
                lines.push(format!("use {prefix}::{}::{};", other.name, function.name));
            }
        }
    }
    lines.sort();
    lines.dedup();
    lines
}

fn verify_source(
    root: &Path,
    node: &ModuleNode,
    source: &str,
    language: CodeLanguage,
) -> std::result::Result<(), String> {
    match language {
        CodeLanguage::Rust => {
            let diagnostics = cargo_check_workspace(root)?;
            let related = diagnostics_for(&diagnostics, &node.path);
            if related.is_empty() {
                Ok(())
            } else {
                Err(format_diagnostics(&related))
            }
        }
        CodeLanguage::BPlus => {
            let errors = bplus_check_file(&node.path, source);
            if errors.is_empty() {
                Ok(())
            } else {
                Err(errors.join(" | "))
            }
        }
    }
}

fn skeleton_for(dag: &ProjectDag, path: &str) -> String {
    dag.scaffold_files()
        .into_iter()
        .find(|(item, _)| item == path)
        .map_or_else(String::new, |(_, source)| source)
}

fn restore_skeleton(root: &Path, dag: &ProjectDag, node: &ModuleNode) {
    let skeleton = skeleton_for(dag, &node.path);
    let _ = write_file(root, &node.path, &skeleton);
}

fn combine_module_source(
    dag: &ProjectDag,
    node: &ModuleNode,
    parts: &[String],
) -> (String, Vec<String>) {
    let body = parts.join("\n\n");
    let imports = dep_imports(dag, node, &body);
    let mut source = String::new();
    for line in &imports {
        source.push_str(line);
        source.push('\n');
    }
    if !imports.is_empty() {
        source.push('\n');
    }
    source.push_str(&body);
    if !source.ends_with('\n') {
        source.push('\n');
    }
    (source, imports)
}

fn synthesize_module(
    root: &Path,
    dag: &ProjectDag,
    node: &ModuleNode,
    config: &RepoConfig,
    brain: &mut BrainModel,
) -> RepoFileResult {
    let mut parts = Vec::new();
    let mut failure = String::new();
    let mut last_task: Option<crate::neuro_agent::AgentTask> = None;
    for function in &node.functions {
        let task = build_task(root, dag, config, node, function);
        last_task = Some(task.clone());
        match run_agent_task_on_brain(root, &task, brain) {
            Ok(outcome) if outcome.success => parts.push(outcome.code),
            Ok(outcome) => {
                failure = format!("{}: {}", function.name, outcome.diagnostics);
                break;
            }
            Err(error) => {
                failure = format!("{}: {error}", function.name);
                break;
            }
        }
    }
    if failure.is_empty() {
        let (source, references) = combine_module_source(dag, node, &parts);
        if source.lines().count() > MAX_FILE_LINES {
            failure = format!("module exceeds {MAX_FILE_LINES} lines");
        } else if let Err(error) = write_file(root, &node.path, &source) {
            failure = error.to_string();
        } else {
            match verify_source(root, node, &source, config.language) {
                Ok(()) => {
                    if let Some(task) = last_task.as_ref() {
                        let tokenizer = crate::code_tokenizer::CodeTokenizer::seeded();
                        let prompt = crate::distill_data::prompt_text(task);
                        let _ = crate::online_distill::distill_pair(
                            &prompt,
                            &source,
                            brain,
                            &tokenizer,
                            crate::online_distill::online_steps_from_env(),
                        );
                    }
                    let _ = bpc_vault::sync_workspace(root);
                    return RepoFileResult {
                        module: node.name.clone(),
                        path: node.path.clone(),
                        functions: node.functions.len(),
                        success: true,
                        diagnostics: String::new(),
                        references,
                    };
                }
                Err(error) => failure = error,
            }
        }
    }
    restore_skeleton(root, dag, node);
    RepoFileResult {
        module: node.name.clone(),
        path: node.path.clone(),
        functions: node.functions.len(),
        success: false,
        diagnostics: failure,
        references: Vec::new(),
    }
}

pub fn run_repo_synth(root: &Path, prompt: &str, config: &RepoConfig) -> Result<RepoReport> {
    let started = Instant::now();
    if config.max_files == 0 {
        return Err(NeuroError::Model(
            "repo max_files must be positive".to_owned(),
        ));
    }
    let dag = decompose_task(prompt, config.language);
    if dag.modules.is_empty() || dag.modules.len() > config.max_files {
        return Err(NeuroError::Model(format!(
            "repo modules {} outside 1..={}",
            dag.modules.len(),
            config.max_files
        )));
    }
    let errors = dag.validate();
    if let Some(first) = errors.first() {
        return Err(NeuroError::Model(format!("repo dag invalid: {first}")));
    }
    let sheaf = crate::sheaf_plan::analyze(&dag);
    if let Some(first) = sheaf.errors.first() {
        return Err(NeuroError::Model(format!("repo sheaf inconsistent: {first}")));
    }
    let scaffold_root = if dag.workspace {
        root.join("crates")
    } else {
        root.join("src")
    };
    fs::create_dir_all(&scaffold_root)
        .map_err(|error| NeuroError::Io(format!("cannot create repo scaffold: {error}")))?;
    if dag.language != CodeLanguage::Rust {
        dag.write_files(root).map_err(NeuroError::Model)?;
    }
    if dag.language == CodeLanguage::Rust {
        crate::repo_workspace::write_manifests(root, &dag)
            .map_err(NeuroError::Model)?;
    }
    let contracts = crate::repo_workspace::index_contracts(root, &dag);
    let _ = bpc_vault::sync_workspace(root);
    let mut brain = load_brain(root)?;
    let mut files = parallel::run_modules(root, &dag, config, &mut brain);
    let vault_nodes = package::finalize(root, prompt, &dag, &mut files);
    let passed = files.iter().filter(|item| item.success).count();
    let failed = files.len().saturating_sub(passed);
    let crates = crate::repo_workspace::crate_names(&dag).len();
    let _ = brain.save_for_root(root);
    Ok(RepoReport {
        language: dag.language,
        modules: dag.modules.len(),
        crates,
        contracts,
        passed,
        failed,
        vault_nodes,
        elapsed_ms: started.elapsed().as_millis(),
        files,
    })
}

#[cfg(test)]
#[path = "repo_synth_tests.rs"]
mod tests;
