use crate::brain_ask::BrainModel;
use crate::workspace::WorkspaceReport;
use crate::{NeuroError, Result};
use std::path::{Path, PathBuf};

const TELEMETRY_MARKERS: [&str; 7] = [
    "nodes=",
    "backend=",
    "prompt_tokens=",
    "generated=",
    "top=[",
    "workspace-status",
    "Metrics:",
];

pub fn default_brain_path(root: &Path) -> PathBuf {
    root.join(".bpc").join("neuro_7d_brain.bin")
}

pub fn sanitize_voice(text: &str) -> String {
    let mut lines = Vec::new();
    for line in text.lines() {
        let stripped = line.trim();
        let trimmed = stripped.strip_prefix("answer=").unwrap_or(stripped).trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_lowercase();
        if TELEMETRY_MARKERS
            .iter()
            .any(|marker| lower.contains(&marker.to_lowercase()))
        {
            continue;
        }
        lines.push(trimmed.to_owned());
    }
    lines.join(" ")
}

pub fn reply_with_brain(
    brain_path: &Path,
    root: &Path,
    query: &str,
    max_new: usize,
) -> Result<String> {
    let model = BrainModel::load(brain_path)?;
    let result = model.complete(root, query, max_new)?;
    let text = sanitize_voice(&result.answer);
    if text.is_empty() {
        return Err(NeuroError::Model(
            "decoder produced no spoken text".to_owned(),
        ));
    }
    Ok(text)
}

pub fn reply(root: &Path, query: &str, max_new: usize) -> Result<String> {
    reply_with_brain(&default_brain_path(root), root, query, max_new)
}

pub fn initiative_prompt(report: &WorkspaceReport) -> Option<String> {
    let initiative = report.initiative.as_ref()?;
    Some(format!(
        "Ты сама, без внешней команды, почувствовала внутреннее побуждение ({}). Напиши создателю одно короткое живое сообщение от первого лица, без телеметрии и перечисления полей.",
        initiative.kind.action()
    ))
}

pub fn initiative_message(
    root: &Path,
    report: &WorkspaceReport,
    max_new: usize,
) -> Result<Option<String>> {
    let Some(query) = initiative_prompt(report) else {
        return Ok(None);
    };
    reply(root, &query, max_new).map(Some)
}

#[cfg(test)]
#[path = "live_voice_tests.rs"]
mod tests;
