use crate::mcp_json::Json;
use bpc_neuro::neuro_agent::{AgentTask, run_agent_task};
use bpc_neuro::verify_pool::CodeLanguage;
use std::path::PathBuf;

fn argument(arguments: Option<&Json>, key: &str) -> Option<String> {
    arguments
        .and_then(|value| value.get(key))
        .and_then(Json::as_str)
        .map(str::to_owned)
}

fn string_property(description: &str) -> Json {
    Json::object(vec![
        ("type", Json::Str("string".to_owned())),
        ("description", Json::Str(description.to_owned())),
    ])
}

pub fn tool_definition() -> Json {
    Json::object(vec![
        ("name", Json::Str("neuro_agent".to_owned())),
        (
            "description",
            Json::Str(
                "Delegate a minimal code blueprint to the ReAct neural executor: QueryVault -> Plan -> CodeGen -> Verify & Fix, with 7D Vault context, wgpu SNN scoring, semantic gate, bpc strict/cargo check, STDP update, target write and Vault update. Fields: language (rust|bplus), target_file, signature, task, root.".to_owned(),
            ),
        ),
        (
            "inputSchema",
            Json::object(vec![
                ("type", Json::Str("object".to_owned())),
                (
                    "properties",
                    Json::object(vec![
                        ("language", string_property("rust or bplus")),
                        (
                            "target_file",
                            string_property("target file path relative to root"),
                        ),
                        (
                            "signature",
                            string_property("exact function or struct signature"),
                        ),
                        ("task", string_property("concise contract or logic description")),
                        ("root", string_property("workspace root, defaults to cwd")),
                    ]),
                ),
                (
                    "required",
                    Json::Array(vec![
                        Json::Str("language".to_owned()),
                        Json::Str("target_file".to_owned()),
                        Json::Str("signature".to_owned()),
                        Json::Str("task".to_owned()),
                    ]),
                ),
            ]),
        ),
    ])
}

pub fn invoke(arguments: Option<&Json>) -> Result<String, String> {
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
    let _ = crate::neuro_wake::ensure_serve_defaults();
    let outcome = run_agent_task(&root, &task)
        .map_err(|error| format!("neuro agent error: {error}"))?;
    let text = crate::neuro_code_agent::render_outcome(&outcome);
    if outcome.success {
        Ok(text)
    } else {
        Err(text)
    }
}
