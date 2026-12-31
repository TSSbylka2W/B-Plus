use super::{RepoConfig, RepoFileResult, synthesize_module};
use crate::brain_model::BrainModel;
use crate::project_dag::ProjectDag;
use std::path::Path;

fn node_depth(dag: &ProjectDag, name: &str) -> usize {
    let Some(node) = dag.modules.iter().find(|item| item.name == name) else {
        return 0;
    };
    node.dependencies
        .iter()
        .map(|dep| node_depth(dag, dep).saturating_add(1))
        .max()
        .unwrap_or(0)
}

fn levels(dag: &ProjectDag) -> Vec<Vec<String>> {
    let max_depth = dag
        .modules
        .iter()
        .map(|node| node_depth(dag, &node.name))
        .max()
        .unwrap_or(0);
    let mut layers = vec![Vec::new(); max_depth.saturating_add(1)];
    for node in &dag.modules {
        let depth = node_depth(dag, &node.name);
        if let Some(layer) = layers.get_mut(depth) {
            layer.push(node.name.clone());
        }
    }
    layers
}

fn merge_brain(brain: &mut BrainModel, baseline: &BrainModel, clones: &[BrainModel]) {
    let count = i64::try_from(clones.len()).unwrap_or(1).max(1);
    for (index, slot) in brain.weights.iter_mut().enumerate() {
        let base = baseline.weights.get(index).copied().unwrap_or(0);
        let mut delta = 0_i64;
        for clone in clones {
            if let Some(weight) = clone.weights.get(index) {
                delta = delta.saturating_add(i64::from(*weight) - i64::from(base));
            }
        }
        let value = i64::from(*slot).saturating_add(delta / count);
        *slot = i8::try_from(value).unwrap_or(if value < 0 { i8::MIN } else { i8::MAX });
    }
}

fn failed_worker(node_name: &str, path: &str, functions: usize) -> RepoFileResult {
    RepoFileResult {
        module: node_name.to_owned(),
        path: path.to_owned(),
        functions,
        success: false,
        diagnostics: "parallel worker panicked".to_owned(),
        references: Vec::new(),
    }
}

pub fn run_modules(
    root: &Path,
    dag: &ProjectDag,
    config: &RepoConfig,
    brain: &mut BrainModel,
) -> Vec<RepoFileResult> {
    let mut files = Vec::new();
    for layer in levels(dag) {
        let baseline = brain.clone();
        let (layer_files, clones) = std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for name in &layer {
                let Some(node) = dag.modules.iter().find(|item| &item.name == name) else {
                    continue;
                };
                let mut local = baseline.clone();
                let handle = scope.spawn(move || {
                    let result = synthesize_module(root, dag, node, config, &mut local);
                    (result, local)
                });
                handles.push(handle);
            }
            let mut results = Vec::new();
            let mut locals = Vec::new();
            for handle in handles {
                match handle.join() {
                    Ok((result, local)) => {
                        results.push(result);
                        locals.push(local);
                    }
                    Err(_) => results.push(failed_worker("", "", 0)),
                }
            }
            (results, locals)
        });
        let mut cursor = 0_usize;
        let mut fixed = Vec::with_capacity(layer_files.len());
        for item in layer_files {
            if item.module.is_empty() && item.path.is_empty() {
                let fallback = layer
                    .get(cursor)
                    .and_then(|name| dag.modules.iter().find(|node| &node.name == name))
                    .map_or(("", "", 0), |node| {
                        (node.name.as_str(), node.path.as_str(), node.functions.len())
                    });
                fixed.push(failed_worker(fallback.0, fallback.1, fallback.2));
            } else {
                fixed.push(item);
            }
            cursor = cursor.saturating_add(1);
        }
        merge_brain(brain, &baseline, &clones);
        files.extend(fixed);
    }
    files
}
