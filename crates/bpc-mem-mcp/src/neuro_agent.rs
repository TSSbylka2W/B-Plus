use crate::json::Value;
use bpc_neuro::neuro_agent::{AgentTask, run_agent_task};
use bpc_neuro::verify_pool::CodeLanguage;
use std::fmt::Write as _;
use std::path::PathBuf;

fn argument(arguments: Option<&Value>, key: &str) -> Option<String> {
    arguments
        .and_then(|value| value.get(key))
        .and_then(Value::str)
        .map(str::to_owned)
}

fn render_outcome(outcome: &bpc_neuro::neuro_agent::AgentOutcome) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "neuro agent: success={} iterations={} batch={} best_reward={} backend={} stdp_updates={} vault_inserted={} elapsed_ms={} tok/s={} vault_ms={} gpu_ms={} verify_ms={}",
        outcome.success,
        outcome.iterations,
        outcome.batch,
        outcome.best_reward_milli,
        outcome.backend,
        outcome.stdp_updates,
        outcome.vault_update.inserted,
        outcome.elapsed_ms,
        outcome.tok_s,
        outcome.vault_ms,
        outcome.gpu_ms,
        outcome.verify_ms
    );
    if !outcome.vault_query.is_empty() {
        let _ = writeln!(
            out,
            "vault_query={} vault_nodes={} vault_context_chars={}",
            outcome.vault_query,
            outcome.vault_nodes,
            outcome.vault_context.chars().count()
        );
    }
    for line in &outcome.plan {
        let _ = writeln!(out, "plan={line}");
    }
    let _ = writeln!(
        out,
        "semantic={} semantic_passed={}",
        outcome.semantic, outcome.semantic_passed
    );
    for line in &outcome.trace {
        let _ = writeln!(out, "trace={line}");
    }
    if outcome.success {
        let _ = writeln!(out, "written={}", outcome.written_path);
        let _ = writeln!(out, "vault={}", outcome.vault_update.path);
    } else {
        let _ = writeln!(out, "diagnostics={}", outcome.diagnostics);
    }
    out
}

pub fn invoke(arguments: Option<&Value>) -> Result<String, String> {
    let language_text =
        argument(arguments, "language").ok_or_else(|| "missing `language` argument".to_owned())?;
    let language = CodeLanguage::parse(&language_text)
        .ok_or_else(|| format!("unknown language `{language_text}` (expected rust or bplus)"))?;
    let target_file =
        argument(arguments, "target_file").ok_or_else(|| "missing `target_file` argument".to_owned())?;
    let signature =
        argument(arguments, "signature").ok_or_else(|| "missing `signature` argument".to_owned())?;
    let task_text =
        argument(arguments, "task").ok_or_else(|| "missing `task` argument".to_owned())?;
    let root = match argument(arguments, "root") {
        Some(value) if !value.trim().is_empty() => PathBuf::from(value),
        _ => std::env::current_dir()
            .map_err(|error| format!("cannot determine current root: {error}"))?,
    };
    let mut task = AgentTask::new(language, &target_file, &signature);
    task.task = Some(task_text);
    task.cargo_check = matches!(language, CodeLanguage::Rust);
    task.validate()
        .map_err(|error| format!("invalid agent task: {error}"))?;
    let outcome = run_agent_task(&root, &task)
        .map_err(|error| format!("neuro agent error: {error}"))?;
    let text = render_outcome(&outcome);
    if outcome.success {
        Ok(text)
    } else {
        Err(text)
    }
}
