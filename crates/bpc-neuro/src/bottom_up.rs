use crate::bottom_up_parse::{FunctionUnit, extract_functions};
use crate::iron_oracle::verify_task_diagnostics;
use crate::neuro_agent::AgentTask;
use crate::verify_pool_types::{VerifyDiagnostic, diagnostic_progress};
use crate::Result;
use std::path::Path;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct BottomUpReport {
    pub applied: bool,
    pub functions: usize,
    pub verified: usize,
    pub stored: usize,
    pub signatures: Vec<String>,
}

fn needs_decomposition(source: &str, units: &[FunctionUnit]) -> bool {
    units.len() > 1 || source.lines().count() > 100
}

pub fn verify_units(task: &AgentTask, source: &str) -> Vec<VerifyDiagnostic> {
    let units = extract_functions(source);
    if units.len() <= 1 {
        return Vec::new();
    }
    let target = crate::decoder_guard::parse_contract(&task.signature).name;
    let mut out = Vec::new();
    for unit in &units {
        if unit.name == target {
            continue;
        }
        let verify_task = AgentTask::new(task.language, &task.target_file, &unit.signature)
            .with_quality(task.quality);
        for item in verify_task_diagnostics(&verify_task, source).into_iter().take(2) {
            out.push(diagnostic_progress(
                &item.code,
                &format!("unit `{}`: {}", unit.name, item.message),
                item.start,
                item.end,
                item.syntax,
                item.progress_milli,
            ));
        }
        if out.len() >= 4 {
            break;
        }
    }
    out
}

pub fn process_success(
    root: &Path,
    task: &AgentTask,
    source: &str,
) -> Result<BottomUpReport> {
    let units = extract_functions(source);
    if !needs_decomposition(source, &units) {
        return Ok(BottomUpReport::default());
    }
    let mut report = BottomUpReport {
        applied: true,
        functions: units.len(),
        ..BottomUpReport::default()
    };
    for (index, unit) in units.iter().enumerate() {
        let verify_task = AgentTask::new(task.language, &task.target_file, &unit.signature);
        let diagnostics = verify_task_diagnostics(&verify_task, source);
        if !diagnostics.is_empty() {
            continue;
        }
        report.verified = report.verified.saturating_add(1);
        if crate::vault_bridge_opt::store_function_signature(
            root,
            &task.target_file,
            task.language,
            index,
            &unit.signature,
        )
        .is_ok()
        {
            report.stored = report.stored.saturating_add(1);
            report.signatures.push(unit.signature.clone());
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::process_success;
    use crate::neuro_agent::AgentTask;
    use crate::verify_pool_types::CodeLanguage;

    #[test]
    fn decomposes_multifunction_source_and_stores_signatures() {
        let root = std::env::temp_dir().join(format!("bpc-bottom-up-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let source = "pub fn add_one(value: i64) -> i64 {\n    return value + 1\n}\n\npub fn add_two(value: i64) -> i64 {\n    return add_one(add_one(value))\n}\n";
        let task = AgentTask::new(
            CodeLanguage::Rust,
            "src/bottom_up.rs",
            "pub fn add_two(value: i64) -> i64",
        );
        let report = process_success(&root, &task, source);
        assert!(report.is_ok());
        if let Ok(value) = report {
            assert!(value.applied);
            assert_eq!(value.functions, 2);
            assert_eq!(value.verified, 2);
            assert_eq!(value.stored, 2);
            assert!(root.join(".bpc").join("vault.idx").exists());
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
