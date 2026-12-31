use crate::neuro_agent::AgentTask;
use crate::project_dag::{FunctionNode, ModuleNode, ProjectDag};
use crate::repo_synth::RepoConfig;
use crate::verify_pool_types::CodeLanguage;
use std::fs;
use std::path::Path;

fn collect_deps<'a>(dag: &'a ProjectDag, name: &str, out: &mut Vec<&'a ModuleNode>) {
    if out.iter().any(|item| item.name == name) {
        return;
    }
    let Some(node) = dag.modules.iter().find(|item| item.name == name) else {
        return;
    };
    for dep in &node.dependencies {
        collect_deps(dag, dep, out);
    }
    out.push(node);
}

pub fn dependency_context(root: &Path, dag: &ProjectDag, node: &ModuleNode) -> String {
    let mut deps: Vec<&ModuleNode> = Vec::new();
    for dep in &node.dependencies {
        collect_deps(dag, dep, &mut deps);
    }
    let mut out = String::new();
    for item in &deps {
        let Ok(source) = fs::read_to_string(root.join(&item.path)) else {
            continue;
        };
        out.push_str("mod ");
        out.push_str(&item.name);
        out.push_str(" {\n");
        out.push_str(&source);
        out.push_str("\n}\n");
    }
    for item in &deps {
        out.push_str("use ");
        out.push_str(&item.name);
        out.push_str("::*;\n");
    }
    out
}

fn signature_for(language: CodeLanguage, function: &FunctionNode) -> String {
    let params: Vec<String> = function
        .params
        .iter()
        .map(|(name, ty)| format!("{name}: {ty}"))
        .collect();
    let arrow = if function.return_type.trim().is_empty() {
        String::new()
    } else {
        format!(" -> {}", function.return_type.trim())
    };
    let prefix = match language {
        CodeLanguage::Rust => "pub fn ",
        CodeLanguage::BPlus => "fn ",
    };
    format!(
        "{prefix}{}({}){arrow}",
        function.name,
        params.join(", ")
    )
}

pub fn build_task(
    root: &Path,
    dag: &ProjectDag,
    config: &RepoConfig,
    node: &ModuleNode,
    function: &FunctionNode,
) -> AgentTask {
    let mut task = AgentTask::new(
        config.language,
        &node.path,
        &signature_for(config.language, function),
    );
    task.task = Some(function.responsibility.clone());
    task.batch = config.batch.clamp(1, 512);
    task.iterations = config.iterations.clamp(1, 8);
    task.write_target = false;
    task.cargo_check = false;
    if config.language == CodeLanguage::Rust {
        let context = dependency_context(root, dag, node);
        if !context.is_empty() {
            let auto = crate::oracle_tests::rust_test_module(&task).unwrap_or_default();
            task.test = Some(format!("{context}\n{auto}"));
        }
    }
    task
}
