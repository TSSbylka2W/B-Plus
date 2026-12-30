use crate::model::Node;
use std::fs;
use std::path::{Path, PathBuf};

const DOC_CHUNK_CHARS: usize = 15_000;

fn slug(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "doc".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn doc_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for candidate in ["CODE_RULES.md", "AGENTS.md"] {
        let path = root.join(candidate);
        if path.is_file() {
            out.push(path);
        }
    }
    let agents = root.join("AGENTS");
    if let Ok(entries) = fs::read_dir(agents) {
        let mut paths: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file()
                    && path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
            })
            .collect();
        paths.sort();
        out.extend(paths);
    }
    out
}

fn class_of(name: &str) -> (u8, Vec<&'static str>) {
    let lower = name.to_ascii_lowercase();
    if lower.contains("gotcha") || lower.contains("postmortem") || lower.contains("pitfall") {
        (3, vec!["doc", "rules", "postmortem", "gotchas", "autosync"])
    } else if lower.contains("error") || lower.contains("strict") {
        (3, vec!["doc", "rules", "errors", "diagnostics", "autosync"])
    } else {
        (4, vec!["doc", "rules", "contract", "autosync"])
    }
}

fn split_lines(text: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut start_line = 1_usize;
    let mut line_number = 0_usize;
    for line in text.lines() {
        line_number += 1;
        let addition = if current.is_empty() {
            line.len()
        } else {
            line.len() + 1
        };
        if !current.is_empty() && current.len() + addition > DOC_CHUNK_CHARS {
            chunks.push(format!("{start_line}\u{1f}{line_number}\u{1f}{current}"));
            current.clear();
            start_line = line_number;
        }
        if line.len() > DOC_CHUNK_CHARS {
            if !current.is_empty() {
                chunks.push(format!("{start_line}\u{1f}{line_number}\u{1f}{current}"));
                current.clear();
            }
            let mut part = String::new();
            let mut part_start = line_number;
            for ch in line.chars() {
                if part.len() + ch.len_utf8() > DOC_CHUNK_CHARS {
                    chunks.push(format!("{part_start}\u{1f}{line_number}\u{1f}{part}"));
                    part.clear();
                    part_start = line_number;
                }
                part.push(ch);
            }
            if !part.is_empty() {
                chunks.push(format!("{part_start}\u{1f}{line_number}\u{1f}{part}"));
            }
            start_line = line_number + 1;
            continue;
        }
        if !current.is_empty() {
            current.push('\n');
        }
        current.push_str(line);
    }
    if !current.is_empty() {
        chunks.push(format!("{start_line}\u{1f}{line_number}\u{1f}{current}"));
    }
    chunks
}

fn doc_nodes_for(root: &Path, path: &Path) -> Vec<Node> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let relative = path.strip_prefix(root).unwrap_or(path);
    let rel_text = relative.to_string_lossy().replace('\\', "/");
    let name = path
        .file_name()
        .map_or_default(|value| value.to_string_lossy().into_owned());
    let (layer, base_tags) = class_of(&name);
    let file_slug = slug(&name);
    let mut tag_values: Vec<String> = base_tags.iter().map(|tag| (*tag).to_owned()).collect();
    tag_values.push(file_slug.clone());
    let mut nodes = Vec::new();
    for (index, chunk) in split_lines(&text).into_iter().enumerate() {
        let mut parts = chunk.splitn(3, '\u{1f}');
        let start = parts.next().unwrap_or("1");
        let end = parts.next().unwrap_or(start);
        let body = parts.next().unwrap_or("");
        let id = format!("doc-{file_slug}-{}", index + 1);
        let title = format!("Doc {name} lines {start}-{end}");
        let tags: Vec<&str> = tag_values.iter().map(String::as_str).collect();
        let full = format!("source: {rel_text} lines {start}-{end}\n{body}");
        nodes.push(Node::new(&id, layer, &title, &tags, &full));
    }
    nodes
}

pub fn doc_nodes(root: &Path) -> Vec<Node> {
    let mut nodes = Vec::new();
    for path in doc_files(root) {
        nodes.extend(doc_nodes_for(root, &path));
    }
    nodes
}

#[cfg(test)]
mod tests {
    use super::{doc_nodes, split_lines};
    use std::fs;

    #[test]
    fn loads_markdown_rules_and_marks_gotchas_postmortem() {
        let root = std::env::temp_dir().join(format!("bpc-docs-test-{}", std::process::id()));
        let agents = root.join("AGENTS");
        let _ = fs::create_dir_all(&agents);
        let _ = fs::write(root.join("CODE_RULES.md"), "# Rules\nNo comments.\n");
        let _ = fs::write(agents.join("GOTCHAS.md"), "# Gotchas\nRebuild bpc-sys.\n");
        let nodes = doc_nodes(&root);
        assert!(
            nodes
                .iter()
                .any(|node| node.tags.iter().any(|tag| tag == "postmortem"))
        );
        assert!(nodes.iter().any(|node| node.body.contains("No comments.")));
        assert_eq!(split_lines("a\nb").len(), 1);
        let _ = fs::remove_dir_all(&root);
    }
}
