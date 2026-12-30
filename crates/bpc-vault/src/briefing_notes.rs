use crate::corpus::allows;
use crate::model::{Node, Vault};
use crate::ranking::{query_terms, score_text};
use crate::text::clip_chars;
use std::collections::BTreeSet;

pub fn relevant_postmortems(
    vault: &Vault,
    terms: &BTreeSet<String>,
    layers: u8,
) -> Vec<(usize, String)> {
    let mut ranked = Vec::new();
    for node in &vault.nodes {
        if node.id.starts_with("tree-project-") || node.id.starts_with("pipeline-") {
            continue;
        }
        if !allows(node.layer, layers) {
            continue;
        }
        let tagged = node.tags.iter().any(|tag| tag == "postmortem")
            || node.id == "ffi-runtime-rebuild"
            || node.id == "postmortem-journal";
        if !tagged {
            continue;
        }
        let title_score = score_text(terms, &node.title);
        let tag_score = score_text(terms, &node.tags.join(" "));
        let body_score = score_text(terms, &node.body);
        let score = title_score * 5 + tag_score * 4 + body_score;
        if score > 0 {
            ranked.push((score, summary_line(node)));
        }
    }
    ranked.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
    ranked.truncate(2);
    ranked
}

fn summary_line(node: &Node) -> String {
    let body = node.body.replace('\n', " ");
    format!("{}: {}", node.title, clip_chars(body.trim(), 900))
}

fn compact_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn recent_summary(node: &Node) -> String {
    let title = compact_spaces(&node.title);
    let body = compact_spaces(&node.body);
    let text = if body.is_empty() {
        title
    } else if title.is_empty() || body.starts_with(&title) {
        body
    } else {
        format!("{title}: {body}")
    };
    clip_chars(&text, 150)
}

pub fn recent_lines(vault: &Vault, max: usize) -> Vec<String> {
    let mut recent: Vec<&Node> = vault
        .nodes
        .iter()
        .filter(|node| {
            node.stamp > 0
                && node.id.starts_with("mem-")
                && !node.id.starts_with("mem-anchor-")
        })
        .collect();
    recent.sort_by(|left, right| {
        right
            .stamp
            .cmp(&left.stamp)
            .then_with(|| left.id.cmp(&right.id))
    });
    recent
        .into_iter()
        .take(max)
        .map(|node| format!("- [L{}] {}", node.layer, recent_summary(node)))
        .collect()
}

fn matching_ecode<'a>(terms: &'a BTreeSet<String>, body_lower: &str) -> Option<&'a String> {
    terms.iter().find(|term| {
        let bytes = term.as_bytes();
        bytes.len() == 5
            && bytes.starts_with(b"e0")
            && bytes.iter().skip(2).all(u8::is_ascii_digit)
            && body_lower.contains(term.as_str())
    })
}

pub fn relevant_knowledge(
    vault: &Vault,
    terms: &BTreeSet<String>,
    layers: u8,
    primary_tokens: &[String],
) -> Vec<String> {
    let primary = query_terms(&primary_tokens.join(" "));
    let mut ranked: Vec<(usize, bool, String)> = Vec::new();
    for node in &vault.nodes {
        if node.id.starts_with("tree-project-")
            || node.id.starts_with("pipeline-")
            || node.id.starts_with("src-")
            || node.id.starts_with("mem-")
            || node.id.starts_with("doc-")
            || node.tags.iter().any(|tag| tag == "canonical_fix")
        {
            continue;
        }
        if !allows(node.layer, layers) {
            continue;
        }
        if node.tags.iter().any(|tag| tag == "postmortem")
            || node.id == "postmortem-journal"
            || node.id == "ffi-runtime-rebuild"
        {
            continue;
        }
        let title_score = score_text(terms, &node.title);
        let tag_text = node.tags.join(" ");
        let tag_score = score_text(terms, &tag_text);
        let body_score = score_text(terms, &node.body);
        let mut score = title_score * 4 + tag_score * 3 + body_score;
        score += score_text(&primary, &node.title) * 6
            + score_text(&primary, &tag_text) * 4
            + score_text(&primary, &node.body) * 2;
        if score == 0 {
            continue;
        }
        let body_lower = node.body.to_lowercase();
        let ecode = matching_ecode(terms, &body_lower);
        if ecode.is_some() {
            score += 50;
        }
        let body = ecode
            .and_then(|code| {
                node.body
                    .lines()
                    .find(|line| line.to_lowercase().contains(code.as_str()))
            })
            .map_or_else(
                || node.body.replace('\n', " "),
                |line| line.replace('\n', " "),
            );
        let line = format!(
            "- [L{}] {}: {}",
            node.layer,
            node.title,
            clip_chars(body.trim(), 175)
        );
        ranked.push((score, ecode.is_some(), line));
    }
    ranked.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| right.1.cmp(&left.1))
            .then_with(|| left.2.cmp(&right.2))
    });
    let has_ecode = ranked.iter().any(|(_, matched, _)| *matched);
    let top = ranked.first().map_or(0, |entry| entry.0);
    ranked
        .into_iter()
        .filter(|(score, matched, _)| {
            (!has_ecode || *matched) && (*score == top || score * 2 >= top)
        })
        .take(2)
        .map(|(_, _, line)| line)
        .collect()
}
