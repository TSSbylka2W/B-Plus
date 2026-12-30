use crate::briefing_notes::{relevant_knowledge, relevant_postmortems};
use crate::briefing_sections::{append_line, append_postmortems, append_recent, append_tail};
use crate::briefing_rank::{
    definition_boost, ecode_paths, extract_paths, path_boost, render_file, task_tokens,
};
use crate::corpus::{CORE_LAYERS, effective_layers};
use crate::ident::query_identifiers;
use crate::model::Vault;
use crate::ranking::score_text;
use crate::template::relevant_template;
use crate::terms::expanded_terms;
use crate::text::clip_chars;
use crate::traceview::find_trace_hits;
use crate::tree::{TreeEntry, format_tree_entry_compact, parse_tree_entry};
use std::collections::BTreeSet;

pub const BRIEFING_LIMIT: usize = 1500;
const INVARIANTS: &str = "INVARIANTS: file <= 300 lines; function <= 100 lines; addr == 0 invalid; zero comments; no unwrap/expect/panic!/#[allow]; lints deny.";
const ABSENT: &str = "ABSENT: no generic Simd<T,N>; no implicit casts; no GC; no runtime reflection; no exceptions/macros; no user-written code descriptions (scanner-only).";

fn task_terms(task: &str) -> BTreeSet<String> {
    expanded_terms(task)
}

fn relevant_files(
    vault: &Vault,
    terms: &BTreeSet<String>,
    identifiers: &[String],
    raw_task: &str,
    tokens: &[String],
    trace_paths: &BTreeSet<String>,
    hint_paths: &BTreeSet<String>,
) -> Vec<(usize, TreeEntry)> {
    let needle = raw_task.trim().to_lowercase();
    let code_paths = ecode_paths(vault, tokens);
    let mut ranked = Vec::new();
    for node in &vault.nodes {
        if !node.id.starts_with("tree-project-") {
            continue;
        }
        for line in node.body.lines() {
            let Some(entry) = parse_tree_entry(line) else {
                continue;
            };
            let compact = format_tree_entry_compact(&entry);
            let path_lower = entry.path.to_lowercase();
            let mut score = score_text(terms, &compact)
                + definition_boost(&entry, identifiers)
                + path_boost(&entry.path, identifiers, tokens);
            if needle.chars().count() >= 4 && path_lower.contains(&needle) {
                score += 8;
            }
            if code_paths.contains(&path_lower) {
                score += 300;
            }
            if hint_paths.contains(&path_lower) {
                score += 220;
            }
            let asks_tests = tokens
                .iter()
                .any(|token| matches!(token.as_str(), "test" | "tests" | "testing"));
            let is_test_path = path_lower.ends_with("/tests.rs")
                || path_lower.contains("_tests.rs")
                || path_lower.contains("/tests/")
                || path_lower.contains("_tests/");
            if is_test_path && !asks_tests {
                continue;
            }
            if trace_paths.contains(&entry.path) {
                score += 200;
            }
            if score > 0 {
                ranked.push((score, entry));
            }
        }
    }
    ranked.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| left.1.path.cmp(&right.1.path))
    });
    ranked
}

fn append_file(out: &mut String, lines: &[String], limit: usize, cap: usize) {
    for line in lines {
        if out.chars().count() + line.chars().count() + 1 > cap {
            return;
        }
        append_line(out, line, limit);
    }
}

fn append_traces(
    out: &mut String,
    vault: &Vault,
    raw_task: &str,
    limit: usize,
) -> BTreeSet<String> {
    let hits = find_trace_hits(vault, raw_task, 2);
    let mut paths = BTreeSet::new();
    if hits.is_empty() {
        return paths;
    }
    append_line(out, "TRACE:", limit);
    let trace_end = limit * 48 / 100;
    for hit in &hits {
        paths.extend(hit.paths.iter().cloned());
        if out.chars().count() + hit.line.chars().count() < trace_end {
            append_line(out, &clip_chars(&hit.line, 300), limit);
        }
    }
    let mut sigs_left = 2_usize;
    for hit in &hits {
        for sig in hit.sigs.iter().take(2) {
            if sigs_left == 0 {
                break;
            }
            if out.chars().count() + sig.chars().count() + 1 > trace_end {
                continue;
            }
            append_line(out, &format!("  {sig}"), limit);
            sigs_left -= 1;
        }
    }
    paths
}

fn append_changed(out: &mut String, changes: &[String], limit: usize) {
    if changes.is_empty() {
        return;
    }
    let shown: Vec<&str> = changes.iter().take(8).map(String::as_str).collect();
    let mut line = format!("CHANGED ({}): {}", changes.len(), shown.join(" "));
    if changes.len() > shown.len() {
        line.push_str(" ...");
    }
    append_line(out, &clip_chars(&line, 360), limit);
}

pub fn briefing(vault: &Vault, task: &str, limit_chars: usize) -> String {
    briefing_with_changes(vault, task, limit_chars, &[])
}

pub fn briefing_with_changes(
    vault: &Vault,
    task: &str,
    limit_chars: usize,
    changes: &[String],
) -> String {
    let limit = limit_chars.clamp(300, BRIEFING_LIMIT);
    let terms = task_terms(task);
    let mut out = String::new();
    append_line(&mut out, INVARIANTS, limit);
    append_line(&mut out, ABSENT, limit);
    append_changed(&mut out, changes, limit);
    append_recent(&mut out, vault, limit);
    let layers = effective_layers(CORE_LAYERS, task);
    let trace_paths = append_traces(&mut out, vault, task, limit);
    let identifiers = query_identifiers(task);
    let tokens = task_tokens(task);
    let postmortems = relevant_postmortems(vault, &terms, layers);
    let knowledge = relevant_knowledge(vault, &terms, layers, &tokens);
    let mut hint_paths = BTreeSet::new();
    for (_, summary) in &postmortems {
        hint_paths.extend(extract_paths(summary));
    }
    for line in &knowledge {
        hint_paths.extend(extract_paths(line));
    }
    let files = relevant_files(
        vault,
        &terms,
        &identifiers,
        task,
        &tokens,
        &trace_paths,
        &hint_paths,
    );
    let include_sandbox = layers & crate::corpus::SANDBOX_LAYERS != 0;
    let template = relevant_template(vault, &terms, include_sandbox);
    append_line(&mut out, "FILES:", limit);
    let know_reserve: usize = if knowledge.is_empty() {
        0
    } else {
        knowledge
            .iter()
            .map(|line| line.chars().count() + 1)
            .sum::<usize>()
            + 7
    };
    let postmortem_reserve = postmortems.first().map_or(26, |(_, summary)| {
        clip_chars(summary, 360).chars().count() + 14
    });
    let current = out.chars().count();
    let tail_reserve = 210;
    let file_cap = limit
        .saturating_sub(know_reserve + postmortem_reserve + tail_reserve)
        .max(current + 40)
        .min(limit);
    let mut seen = BTreeSet::new();
    let mut top_path: Option<String> = None;
    for (_, entry) in &files {
        if out.chars().count() >= file_cap || top_path.is_some() && seen.len() >= 2 {
            break;
        }
        if !seen.insert(entry.path.clone()) {
            continue;
        }
        let rendered = render_file(entry, &terms, &identifiers);
        if seen.len() > 1 && rendered.len() > 1 {
            let need: usize = rendered
                .iter()
                .take(2)
                .map(|line| line.chars().count() + 1)
                .sum();
            if out.chars().count() + need > file_cap {
                break;
            }
        }
        if top_path.is_none() {
            top_path = Some(entry.path.clone());
        }
        append_file(&mut out, &rendered, limit, file_cap);
    }
    if seen.is_empty() {
        append_line(
            &mut out,
            "- none matched; call mem7d_recall for rules",
            limit,
        );
    }
    if !knowledge.is_empty() {
        append_line(&mut out, "KNOW:", limit);
        for line in &knowledge {
            append_line(&mut out, line, limit);
        }
    }
    append_postmortems(&mut out, &postmortems, limit);
    append_tail(&mut out, template, top_path, limit);
    clip_chars(&out, limit)
}
