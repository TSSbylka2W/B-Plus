use bpc_vault::{Node, Vault};
use std::path::Path;

fn clip_line(text: &str, limit: usize) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .chars()
        .take(limit)
        .collect()
}

fn neighbor_score(node: &Node, parent: &str, stem: &str, target: &str) -> usize {
    let title = node.title.replace('\\', "/");
    if title == target {
        return 0;
    }
    let haystack = format!(
        "{} {} {} {}",
        node.id,
        node.title,
        node.body,
        node.tags.join(" ")
    )
    .to_ascii_lowercase();
    let mut score = 0_usize;
    if !parent.is_empty() && haystack.contains(&parent.to_ascii_lowercase()) {
        score = score.saturating_add(4);
    }
    if !stem.is_empty()
        && title
            .to_ascii_lowercase()
            .contains(&stem.to_ascii_lowercase())
    {
        score = score.saturating_add(2);
    }
    let extension = Path::new(&title).extension();
    if extension
        .is_some_and(|ext| ext.eq_ignore_ascii_case("bplus") || ext.eq_ignore_ascii_case("rs"))
    {
        score = score.saturating_add(1);
    }
    score
}

fn type_tokens(text: &str) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let mut tokens: Vec<String> = Vec::new();
    for word in lower.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_') {
        let mapped = match word {
            "i8" | "i16" | "i32" | "i64" | "isize" | "u8" | "u16" | "u32" | "u64" | "usize"
            | "bool" | "char" | "str" | "string" | "vec" | "option" | "result" | "slice"
            | "tuple" => Some(word),
            _ => None,
        };
        if let Some(token) = mapped
            && !tokens.iter().any(|item| item == token)
        {
            tokens.push(token.to_owned());
        }
    }
    if lower.contains("&str") && !tokens.iter().any(|item| item == "str") {
        tokens.push("str".to_owned());
    }
    if lower.contains("&[") && !tokens.iter().any(|item| item == "slice") {
        tokens.push("slice".to_owned());
    }
    if lower.contains('(') && !tokens.iter().any(|item| item == "tuple") {
        tokens.push("tuple".to_owned());
    }
    tokens
}

fn collapse(text: &str, limit: usize) -> String {
    text.split_whitespace()
        .collect::<Vec<&str>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect()
}

pub fn typed_examples(vault: &Vault, signature: &str, limit: usize) -> Vec<String> {
    let tokens = type_tokens(signature);
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut ranked: Vec<(usize, usize, String)> = vault
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            let body = node.body.to_ascii_lowercase();
            let matches = tokens
                .iter()
                .filter(|token| body.contains(token.as_str()))
                .count();
            if matches == 0 {
                return None;
            }
            let layer_bonus = if node.layer >= 4 { 2 } else { 1 };
            let score = matches.saturating_mul(4).saturating_add(layer_bonus);
            let example = format!("{} :: {}", node.title, collapse(&node.body, 150));
            Some((score, index, example))
        })
        .collect();
    ranked.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
    ranked
        .into_iter()
        .take(limit)
        .map(|(_, _, line)| line)
        .collect()
}

pub fn neighbor_lines(vault: &Vault, target: &str, limit: usize) -> Vec<String> {
    let normalized = target.replace('\\', "/");
    let parent = normalized.rsplit_once('/').map_or("", |(head, _)| head);
    let stem = Path::new(target)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    let mut ranked: Vec<(usize, usize, String)> = vault
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            let score = neighbor_score(node, parent, stem, &normalized);
            if score == 0 {
                return None;
            }
            let line = format!("{}: {}", node.title, clip_line(&node.body, 72));
            Some((score, index, line))
        })
        .collect();
    ranked.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
    ranked
        .into_iter()
        .take(limit)
        .map(|(_, _, line)| line)
        .collect()
}
