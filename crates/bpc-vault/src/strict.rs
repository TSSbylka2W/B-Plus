use crate::model::Node;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

struct CodeInfo {
    location: String,
    hint: String,
}

fn collect_sources(directory: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    for path in paths {
        let name = path
            .file_name()
            .map_or_default(|value| value.to_string_lossy().into_owned());
        if path.is_dir() {
            if name == "target" || name == ".git" {
                continue;
            }
            collect_sources(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs")
            && !name.contains("tests")
            && !name.starts_with("explain")
        {
            out.push(path);
        }
    }
}

fn quoted_literals(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut inside = false;
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            if inside {
                current.push(ch);
            }
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            if inside {
                out.push(std::mem::take(&mut current));
            }
            inside = !inside;
            continue;
        }
        if inside {
            current.push(ch);
        }
    }
    out
}

fn hint_from(lines: &[&str], index: usize, code: &str) -> String {
    let mut best = String::new();
    for offset in 0..3 {
        let Some(line) = lines.get(index + offset) else {
            break;
        };
        for literal in quoted_literals(line) {
            let trimmed = literal.trim();
            if trimmed == code
                || trimmed.starts_with("E0")
                || trimmed.chars().count() < 8
                || !trimmed.chars().any(char::is_alphabetic)
            {
                continue;
            }
            let clipped: String = trimmed.chars().take(120).collect();
            if clipped.len() > best.len() {
                best = clipped;
            }
        }
    }
    best
}

fn codes_in_line(line: &str) -> Vec<String> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut cursor = 0_usize;
    while cursor + 7 <= bytes.len() {
        let Some(rest) = line.get(cursor..) else {
            break;
        };
        let Some(offset) = rest.find("\"E0") else {
            break;
        };
        let start = cursor + offset + 1;
        let end = start + 5;
        if end < bytes.len()
            && bytes.get(end) == Some(&b'"')
            && bytes
                .get(start..end)
                .is_some_and(|raw| raw.iter().skip(1).all(u8::is_ascii_digit))
            && let Some(code) = line.get(start..end)
        {
            out.push(code.to_owned());
        }
        cursor = start + 1;
    }
    out
}

fn scan_file(root: &Path, path: &Path, codes: &mut BTreeMap<String, CodeInfo>) {
    let Ok(source) = fs::read_to_string(path) else {
        return;
    };
    let relative = path.strip_prefix(root).unwrap_or(path);
    let rel_text = relative.to_string_lossy().replace('\\', "/");
    let lines: Vec<&str> = source.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        for code in codes_in_line(line) {
            if codes.contains_key(&code) {
                continue;
            }
            let location = format!("{rel_text}:{}", index + 1);
            let hint = hint_from(&lines, index, &code);
            codes.insert(code, CodeInfo { location, hint });
        }
    }
}

fn make_nodes(codes: BTreeMap<String, CodeInfo>) -> Vec<Node> {
    let mut buckets: BTreeMap<String, Vec<(String, CodeInfo)>> = BTreeMap::new();
    for (code, info) in codes {
        if code.len() < 3 {
            continue;
        }
        let prefix = code.get(..3).unwrap_or("E0").to_ascii_uppercase();
        buckets.entry(prefix).or_default().push((code, info));
    }
    let mut nodes = Vec::new();
    for (prefix, entries) in buckets {
        let lower = prefix.to_ascii_lowercase();
        let mut body = String::new();
        for (code, info) in entries {
            if !body.is_empty() {
                body.push('\n');
            }
            body.push_str(&code);
            body.push_str(" [");
            body.push_str(&info.location);
            body.push(']');
            if !info.hint.is_empty() {
                body.push(' ');
                body.push_str(&info.hint);
            }
        }
        let id = format!("strict-{lower}xx");
        let title = format!("Compiler diagnostics {prefix}xx");
        let tags = ["errors", "strict", "bpc-strict", "autosync", lower.as_str()];
        nodes.push(Node::new(&id, 3, &title, &tags, &body));
    }
    nodes
}

pub fn strict_nodes(root: &Path) -> Vec<Node> {
    let crates_dir = root.join("crates");
    if !crates_dir.is_dir() {
        return Vec::new();
    }
    let mut files = Vec::new();
    collect_sources(&crates_dir.join("bpc-strict").join("src"), &mut files);
    let Ok(entries) = fs::read_dir(&crates_dir) else {
        return Vec::new();
    };
    let mut other: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_dir() && path.file_name().and_then(|name| name.to_str()) != Some("bpc-strict")
        })
        .collect();
    other.sort();
    for path in other {
        collect_sources(&path.join("src"), &mut files);
    }
    let mut codes = BTreeMap::new();
    for path in files {
        scan_file(root, &path, &mut codes);
    }
    make_nodes(codes)
}

#[cfg(test)]
mod tests {
    use super::strict_nodes;
    use std::fs;

    #[test]
    fn extracts_strict_error_codes() {
        let root = std::env::temp_dir().join(format!("bpc-strict-test-{}", std::process::id()));
        let src = root.join("crates").join("bpc-strict").join("src");
        let _ = fs::create_dir_all(&src);
        let _ = fs::write(
            src.join("checker.rs"),
            "self.report(\"E0415\", \"thread escapes scope\", span, \"join it\");\n",
        );
        let nodes = strict_nodes(&root);
        assert!(nodes.iter().any(|node| node.body.contains("E0415")));
        let _ = fs::remove_dir_all(&root);
    }
}
