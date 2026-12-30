use crate::error::CliError;
use crate::native::write_stdout;
use crate::neuro_cmd::workspace_root;
use crate::neuro_json::{Json, escape, parse};
use bpc_neuro::neuro_agent::{AgentOutcome, AgentTask, EditMode, run_agent_task};
use bpc_neuro::verify_pool::CodeLanguage;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

fn required_string(root: &Json, key: &str) -> Result<String, String> {
    root.get(key)
        .and_then(Json::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("task field `{key}` must be a string"))
}

fn optional_string(root: &Json, keys: &[&str]) -> Result<Option<String>, String> {
    for key in keys {
        if let Some(value) = root.get(key)
            && !matches!(value, Json::Null)
        {
            let text = value
                .as_str()
                .ok_or_else(|| format!("task field `{key}` must be a string"))?;
            return Ok(Some(text.to_owned()));
        }
    }
    Ok(None)
}

fn optional_usize(root: &Json, key: &str) -> Result<Option<usize>, String> {
    let Some(value) = root.get(key) else {
        return Ok(None);
    };
    let Json::Num(number) = value else {
        return Err(format!("task field `{key}` must be a number"));
    };
    if !number.is_finite() || *number < 0.0 {
        return Err(format!("task field `{key}` must be non-negative"));
    }
    let parsed = number
        .to_string()
        .parse::<usize>()
        .map_err(|_| format!("task field `{key}` must be an integer"))?;
    Ok(Some(parsed))
}

fn optional_bool(root: &Json, key: &str) -> Result<Option<bool>, String> {
    root.get(key).map_or(Ok(None), |value| {
        value
            .as_bool()
            .map(Some)
            .ok_or_else(|| format!("task field `{key}` must be a boolean"))
    })
}

use crate::neuro_code_agent_patch::parse_patch_span;

pub fn parse_task(text: &str) -> Result<AgentTask, String> {
    let cleaned = text.trim_start_matches('\u{feff}');
    let parsed = parse(cleaned).ok_or_else(|| "invalid task json".to_owned())?;
    if !matches!(parsed, Json::Obj(_)) {
        return Err("task blueprint must be a json object".to_owned());
    }
    let language_text = required_string(&parsed, "language")?;
    let language = CodeLanguage::parse(&language_text)
        .ok_or_else(|| format!("unknown task language `{language_text}`"))?;
    let target_file = required_string(&parsed, "target_file")?;
    let signature = required_string(&parsed, "signature")?;
    let mut task = AgentTask::new(language, &target_file, &signature);
    task.task = optional_string(&parsed, &["task"])?;
    task.test = optional_string(&parsed, &["test_code", "test"])?;
    if let Some(batch) = optional_usize(&parsed, "batch")? {
        task.batch = batch;
    }
    if let Some(iterations) = optional_usize(&parsed, "iterations")? {
        task.iterations = iterations;
    }
    if let Some(cargo_check) = optional_bool(&parsed, "cargo_check")? {
        task.cargo_check = cargo_check;
    }
    if let Some(optimize) = optional_bool(&parsed, "optimize")? {
        task.optimize = optimize;
    }
    if let Some(seed_source) = optional_string(&parsed, &["seed_source"])? {
        task.seed_source = Some(seed_source);
    }
    if let Some(write_target) = optional_bool(&parsed, "write_target")? {
        task.write_target = write_target;
    }
    if let Some(mode) = optional_string(&parsed, &["edit_mode"])? {
        task.edit_mode = EditMode::parse(&mode)
            .ok_or_else(|| format!("unknown edit_mode `{mode}`"))?;
    }
    if let Some(start) = optional_usize(&parsed, "patch_start")? {
        task.patch_start = Some(u32::try_from(start).unwrap_or(u32::MAX));
    }
    if let Some(end) = optional_usize(&parsed, "patch_end")? {
        task.patch_end = Some(u32::try_from(end).unwrap_or(u32::MAX));
    }
    if let Some(value) = parsed.get("patch_span") {
        parse_patch_span(value, &mut task)?;
    }
    task.validate()
        .map_err(|error| format!("invalid agent task: {error}"))?;
    Ok(task)
}

pub fn extract_blueprint(text: &str) -> Option<String> {
    let trimmed = text.trim().trim_start_matches('\u{feff}');
    if trimmed.starts_with('{') && parse_task(trimmed).is_ok() {
        return Some(trimmed.to_owned());
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end <= start {
        return None;
    }
    let candidate = trimmed.get(start..=end)?;
    if parse_task(candidate).is_ok() {
        Some(candidate.to_owned())
    } else {
        None
    }
}

fn json_string_array(items: &[String]) -> String {
    items
        .iter()
        .map(|item| format!("\"{}\"", escape(item)))
        .collect::<Vec<String>>()
        .join(",")
}

pub fn render_outcome(outcome: &AgentOutcome) -> String {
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
        "semantic={} semantic_passed={} formulas={} optimizations={} cost={}->{}",
        outcome.semantic,
        outcome.semantic_passed,
        outcome.optimization_formulas.join(","),
        outcome.optimizations_applied.join(","),
        outcome.baseline_cost,
        outcome.optimized_cost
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

pub fn outcome_json(outcome: &AgentOutcome) -> String {
    format!(
        "{{\"success\":{},\"iterations\":{},\"batch\":{},\"best_reward_milli\":{},\"elapsed_ms\":{},\"tok_s\":{},\"vault_ms\":{},\"gpu_ms\":{},\"verify_ms\":{},\"token_count\":{},\"diagnostics\":\"{}\",\"code\":\"{}\",\"written_path\":\"{}\",\"backend\":\"{}\",\"stdp_updates\":{},\"vault_inserted\":{},\"vault_path\":\"{}\",\"vault_query\":\"{}\",\"vault_nodes\":{},\"vault_context\":\"{}\",\"plan\":[{}],\"semantic\":\"{}\",\"semantic_passed\":{},\"optimization_formulas\":[{}],\"optimizations_applied\":[{}],\"baseline_cost\":{},\"optimized_cost\":{},\"trace\":[{}]}}",
        outcome.success,
        outcome.iterations,
        outcome.batch,
        outcome.best_reward_milli,
        outcome.elapsed_ms,
        outcome.tok_s,
        outcome.vault_ms,
        outcome.gpu_ms,
        outcome.verify_ms,
        outcome.token_count,
        escape(&outcome.diagnostics),
        escape(&outcome.code),
        escape(&outcome.written_path),
        escape(&outcome.backend),
        outcome.stdp_updates,
        outcome.vault_update.inserted,
        escape(&outcome.vault_update.path),
        escape(&outcome.vault_query),
        outcome.vault_nodes,
        escape(&outcome.vault_context),
        json_string_array(&outcome.plan),
        escape(&outcome.semantic),
        outcome.semantic_passed,
        json_string_array(&outcome.optimization_formulas),
        json_string_array(&outcome.optimizations_applied),
        outcome.baseline_cost,
        outcome.optimized_cost,
        json_string_array(&outcome.trace)
    )
}

pub fn execute(root: &Path, task: &AgentTask) -> Result<AgentOutcome, CliError> {
    task.validate()
        .map_err(|error| CliError::usage(format!("invalid agent task: {error}")))?;
    run_agent_task(root, task)
        .map_err(|error| CliError::Runtime(format!("neuro agent error: {error}")))
}

pub fn run_task_file(
    path: &str,
    batch: Option<usize>,
    iterations: Option<usize>,
    cargo_check: bool,
) -> Result<u8, CliError> {
    let text = fs::read_to_string(path)
        .map_err(|error| CliError::io(format!("cannot read task `{path}`: {error}")))?;
    let mut task = parse_task(&text).map_err(CliError::usage)?;
    if let Some(batch) = batch {
        task.batch = batch;
    }
    if let Some(iterations) = iterations {
        task.iterations = iterations;
    }
    if cargo_check {
        task.cargo_check = true;
    }
    let root = workspace_root()?;
    let outcome = execute(&root, &task)?;
    write_stdout(render_outcome(&outcome).as_bytes()).map(|()| u8::from(!outcome.success))
}

pub fn run(
    language: &str,
    target: &str,
    signature: &str,
    test: Option<&str>,
    batch: usize,
    iterations: usize,
    cargo_check: bool,
) -> Result<u8, CliError> {
    let Some(parsed_language) = CodeLanguage::parse(language) else {
        return Err(CliError::usage(format!(
            "unknown agent language `{language}` (expected rust or bplus)"
        )));
    };
    let mut task = AgentTask::new(parsed_language, target, signature);
    task.test = test.map(str::to_owned);
    task.batch = batch;
    task.iterations = iterations;
    task.cargo_check = cargo_check;
    let root = workspace_root()?;
    let outcome = execute(&root, &task)?;
    write_stdout(render_outcome(&outcome).as_bytes()).map(|()| u8::from(!outcome.success))
}
