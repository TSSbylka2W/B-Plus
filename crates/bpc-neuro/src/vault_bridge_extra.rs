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
    let haystack = format!("{} {} {} {}", node.id, node.title, node.body, node.tags.join(" "))
        .to_ascii_lowercase();
    let mut score = 0_usize;
    if !parent.is_empty() && haystack.contains(&parent.to_ascii_lowercase()) {
        score = score.saturating_add(4);
    }
    if !stem.is_empty() && title.to_ascii_lowercase().contains(&stem.to_ascii_lowercase()) {
        score = score.saturating_add(2);
    }
    let extension = Path::new(&title).extension();
    if extension.is_some_and(|ext| ext.eq_ignore_ascii_case("bplus") || ext.eq_ignore_ascii_case("rs")) {
        score = score.saturating_add(1);
    }
    score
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
    ranked.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| left.1.cmp(&right.1))
    });
    ranked
        .into_iter()
        .take(limit)
        .map(|(_, _, line)| line)
        .collect()
}
