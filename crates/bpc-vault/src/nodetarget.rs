use crate::corpus::allows;
use crate::ctxcode::{append_line, append_line_target, read_source_lines};
use crate::model::{Node, Vault};
use crate::text::occurrences;
use crate::tree::TreeEntry;
use std::path::Path;

const MIN_TERM: usize = 3;

fn find_node<'a>(vault: &'a Vault, needle: &str, layers: u8) -> Option<&'a Node> {
    let terms: Vec<String> = occurrences(needle)
        .into_iter()
        .filter(|term| term.chars().count() >= MIN_TERM)
        .collect();
    let mut best: Option<(usize, &Node)> = None;
    for node in &vault.nodes {
        if node.id.starts_with("tree-project-")
            || node.id.starts_with("pipeline-")
            || node.id.starts_with("src-")
            || !allows(node.layer, layers)
        {
            continue;
        }
        let id = node.id.to_lowercase();
        let title = node.title.to_lowercase();
        let tags = node.tags.join(" ").to_lowercase();
        let body = node.body.to_lowercase();
        let exact = id == needle
            || title == needle
            || needle.chars().count() >= 4
                && (id.contains(needle) || title.contains(needle) || tags.contains(needle));
        let hits = terms
            .iter()
            .filter(|term| {
                id.contains(term.as_str())
                    || title.contains(term.as_str())
                    || tags.contains(term.as_str())
                    || body.contains(term.as_str())
            })
            .count();
        let score = if exact {
            1000
        } else if !terms.is_empty() && hits == terms.len() {
            100 + hits
        } else {
            hits * 4
        };
        if score == 0 {
            continue;
        }
        if best.is_none_or(|(old, _)| score > old) {
            best = Some((score, node));
        }
    }
    best.map(|(_, node)| node)
}

fn is_ecode(needle: &str) -> bool {
    let bytes = needle.as_bytes();
    bytes.len() == 5
        && bytes.starts_with(b"e0")
        && bytes.iter().skip(2).all(u8::is_ascii_digit)
}

fn parse_location(line: &str) -> Option<(String, usize)> {
    let start = line.find('[')? + 1;
    let rest = line.get(start..)?;
    let end = rest.find(']')?;
    let inner = rest.get(..end)?.trim();
    let (path, line_raw) = inner.rsplit_once(':')?;
    let is_rs = std::path::Path::new(path)
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|ext| ext == "rs");
    if !is_rs {
        return None;
    }
    let line_no = line_raw.parse::<usize>().ok()?;
    if line_no == 0 {
        return None;
    }
    Some((path.to_owned(), line_no))
}

pub fn append_node_target(
    out: &mut String,
    vault: &Vault,
    target: &str,
    layers: u8,
    limit: usize,
    root: Option<&Path>,
    entries: &[TreeEntry],
) -> bool {
    let needle = target.trim().to_lowercase();
    let Some(node) = find_node(vault, &needle, layers) else {
        return false;
    };
    append_line(
        out,
        &format!("NODE [L{}] {} - {}", node.layer, node.id, node.title),
        limit,
    );
    append_line(out, &format!("tags: {}", node.tags.join(" ")), limit);
    let focused = if is_ecode(&needle) {
        node.body
            .lines()
            .find(|line| line.to_lowercase().contains(needle.as_str()))
    } else {
        None
    };
    let body = focused.unwrap_or(node.body.as_str()).replace('\n', " ");
    append_line(out, &body, limit);
    if let (Some(line), Some(dir)) = (focused, root)
        && let Some((path, line_no)) = parse_location(line)
        && let Some(entry) = entries.iter().find(|entry| entry.path == path)
    {
        let source = read_source_lines(dir, &path);
        let _ = append_line_target(out, entry, line_no, &source, limit);
    }
    true
}
