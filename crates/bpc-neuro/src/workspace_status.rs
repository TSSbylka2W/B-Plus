use crate::brain_ask::{AskResult, GeneratedToken};
use crate::deliberation::{HomeostasisReport, generate_goal};
use crate::neuromodulation::NeuromodState;
use crate::workspace::WorkspaceReport;
use std::fmt::Write as _;
use std::path::Path;

#[derive(Clone, Debug, Default)]
struct Metrics {
    bplus: Option<String>,
    rust: Option<String>,
    tests: Option<String>,
}

fn metric_value(text: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}=");
    text.lines().find_map(|line| {
        line.trim()
            .strip_prefix(&prefix)
            .map(|value| value.trim().to_owned())
    })
}

fn metrics_from_file(root: &Path) -> Option<String> {
    let path = root.join(".bpc").join("neuro_metrics.txt");
    std::fs::read_to_string(path).ok()
}

fn pass_at_one(line: &str, needle: &str) -> Option<String> {
    if !line.contains(needle) {
        return None;
    }
    let tail = line.split("pass@1=").nth(1)?;
    let value = tail.split_whitespace().next()?;
    (!value.is_empty()).then(|| value.to_owned())
}

fn latest_log_metric(root: &Path, needle: &str) -> Option<String> {
    let dir = root.join(".bpc");
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "log"))
        .collect();
    entries.sort_by_key(|path| {
        std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok()
    });
    for path in entries.into_iter().rev() {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Some(value) = text
            .lines()
            .rev()
            .find_map(|line| pass_at_one(line, needle))
        {
            return Some(value);
        }
    }
    None
}

fn tests_from_log(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join("target").join("lib_tests.txt")).ok()?;
    text.lines().rev().find_map(|line| {
        let rest = line.split("test result: ok. ").nth(1)?;
        rest.split_whitespace().next().map(str::to_owned)
    })
}

fn metrics(root: &Path) -> Metrics {
    if let Some(text) = metrics_from_file(root) {
        return Metrics {
            bplus: metric_value(&text, "bplus"),
            rust: metric_value(&text, "rust"),
            tests: metric_value(&text, "tests"),
        };
    }
    Metrics {
        bplus: latest_log_metric(root, "BENCH_BPLUS TOTAL"),
        rust: latest_log_metric(root, "BENCH TOTAL"),
        tests: tests_from_log(root),
    }
}

fn vault_summary(root: &Path) -> String {
    let vault = bpc_vault::load_index(root).unwrap_or_else(|_| bpc_vault::build_vault(root));
    let mut layers = [false; 8];
    for node in &vault.nodes {
        let index = usize::from(node.layer.min(7));
        if let Some(slot) = layers.get_mut(index) {
            *slot = true;
        }
    }
    let active = layers.iter().filter(|item| **item).count();
    format!(
        "7D Vault: nodes={} layers={} path={}",
        vault.nodes.len(),
        active,
        bpc_vault::default_index_path(root).display()
    )
}

fn golden_summary(root: &Path) -> String {
    let path = crate::golden::golden_path(root);
    std::fs::metadata(&path).map_or_else(
        |_| format!("Golden Checkpoint: missing path={}", path.display()),
        |meta| {
            format!(
                "Golden Checkpoint: present bytes={} path={}",
                meta.len(),
                path.display()
            )
        },
    )
}

fn metrics_line(root: &Path) -> String {
    let snapshot = metrics(root);
    let bplus = snapshot.bplus.unwrap_or_else(|| "n/a".to_owned());
    let rust = snapshot.rust.unwrap_or_else(|| "n/a".to_owned());
    let tests = snapshot.tests.unwrap_or_else(|| "n/a".to_owned());
    format!("Metrics: B-Plus pass@1={bplus} Rust hard_benchmark pass@1={rust} tests={tests}")
}

fn goal_line(report: Option<&WorkspaceReport>) -> String {
    let monitor = HomeostasisReport::default();
    let mut neuromod = NeuromodState::new();
    if let Some(report) = report {
        report.neuromod.sync_legacy(&mut neuromod);
    }
    let goal = generate_goal(&monitor, &neuromod);
    format!(
        "Goal: {:?} {} target={} priority={} reward_milli={}",
        goal.kind, goal.description, goal.target, goal.priority, goal.expected_reward_milli
    )
}

pub fn render_with_report(root: &Path, report: Option<&WorkspaceReport>) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Настя на связи, состояние живое.");
    let _ = writeln!(out, "{}", vault_summary(root));
    let _ = writeln!(out, "{}", golden_summary(root));
    let _ = writeln!(out, "{}", metrics_line(root));
    let _ = writeln!(out, "{}", goal_line(report));
    out
}

pub fn render(root: &Path) -> String {
    render_with_report(root, None)
}

fn normalized_tokens(query: &str) -> Vec<String> {
    query
        .to_lowercase()
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn is_status_query(query: &str) -> bool {
    let trimmed = query.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 160 {
        return false;
    }
    let lower = trimmed.to_lowercase();
    let tokens = normalized_tokens(trimmed);
    let greetings = [
        "привет",
        "здравствуй",
        "здравствуйте",
        "хай",
        "hello",
        "hi",
        "hey",
    ];
    let status_phrases = [
        "как ты",
        "как дела",
        "как состояние",
        "статус",
        "отчет",
        "отчёт",
        "состояние",
        "how are you",
        "status",
        "report",
        "wellbeing",
    ];
    let has_greeting = tokens
        .iter()
        .any(|token| greetings.contains(&token.as_str()));
    let has_status = status_phrases.iter().any(|phrase| lower.contains(phrase));
    has_greeting || has_status
}

pub fn status_result(root: &Path, query: &str) -> crate::Result<AskResult> {
    let prepared = crate::ask_bridge::prepare(root, query);
    let answer = render_with_report(root, Some(&prepared.report));
    let generated: Vec<GeneratedToken> = answer
        .split_whitespace()
        .take(32)
        .enumerate()
        .map(|(index, word)| GeneratedToken {
            id: crate::usize_to_u32(index),
            text: word.to_owned(),
            score: 1.0,
        })
        .collect();
    let vault_nodes = prepared.vault_nodes;
    let grounding = prepared.grounding;
    let contract = prepared.report.contract;
    Ok(AskResult {
        backend: "workspace-status",
        lanes: 1,
        prompt_tokens: Vec::new(),
        context_tokens: 0,
        vault_nodes,
        grounding,
        contract,
        top: Vec::new(),
        generated,
        answer,
    })
}

#[cfg(test)]
#[path = "workspace_status_tests.rs"]
mod tests;
