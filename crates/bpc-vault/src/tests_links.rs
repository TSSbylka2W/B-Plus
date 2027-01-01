use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const SKIP_DIRS: [&str; 8] = [
    "target",
    ".git",
    ".bpc",
    "node_modules",
    "fuzz",
    "dist",
    "archive",
    "__pycache__",
];
const MAX_DEPTH: usize = 8;
const MAX_BODY_LINES: usize = 80;
const MAX_FILES: usize = 400;

fn is_test_path(relative: &str) -> bool {
    let is_rs = Path::new(relative)
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|ext| ext == "rs");
    is_rs
        && (relative.contains("/tests/")
            || relative.ends_with("_tests.rs")
            || relative.ends_with("/tests.rs"))
}

fn walk(directory: &Path, root: &Path, depth: usize, out: &mut Vec<String>) {
    if depth > MAX_DEPTH || out.len() >= MAX_FILES {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    for path in paths {
        if out.len() >= MAX_FILES {
            return;
        }
        let name = path
            .file_name()
            .map_or_default(|value| value.to_string_lossy().into_owned());
        if path.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) || name.starts_with('.') {
                continue;
            }
            walk(&path, root, depth + 1, out);
            continue;
        }
        let relative = path.strip_prefix(root).unwrap_or(&path);
        let rel = relative.to_string_lossy().replace('\\', "/");
        if is_test_path(&rel) {
            out.push(rel);
        }
    }
}

fn parse_fn_name(line: &str) -> Option<String> {
    let masked = crate::scanutil::mask_line(line);
    let position = masked.find("fn ")?;
    let rest = masked.get(position + 3..)?.trim_start();
    let end = rest
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
        .unwrap_or(rest.len());
    let name = rest.get(..end)?;
    if name.is_empty() {
        None
    } else {
        Some(name.to_owned())
    }
}

fn test_functions(source: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = source.lines().collect();
    let mut out = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if line.trim() != "#[test]" {
            continue;
        }
        let window = lines
            .iter()
            .enumerate()
            .skip(index + 1)
            .take(4)
            .filter_map(|(offset, raw)| parse_fn_name(raw).map(|name| (offset + 1, name)));
        if let Some((line_no, name)) = window.into_iter().next() {
            out.push((line_no, name));
        }
    }
    out
}

fn body_text(lines: &[&str], start_index: usize) -> String {
    let mut out = String::new();
    for line in lines.iter().skip(start_index).take(MAX_BODY_LINES) {
        out.push_str(line);
        out.push('\n');
        if line.starts_with('}') {
            break;
        }
    }
    out
}

fn crate_name(relative: &str) -> Option<&str> {
    relative.strip_prefix("crates/")?.split('/').next()
}

fn collect_hits(relative: &str, source: &str, symbols: &[String], out: &mut Vec<String>) {
    if symbols.is_empty() {
        return;
    }
    let needles: Vec<String> = symbols.iter().map(|name| format!("{name}(")).collect();
    let lines: Vec<&str> = source.lines().collect();
    for (line_no, name) in test_functions(source) {
        let body = body_text(&lines, line_no);
        if !needles.iter().any(|needle| body.contains(needle)) {
            continue;
        }
        let command = crate_name(relative).map_or_else(
            || format!("cargo test {name}"),
            |krate| format!("cargo test -p {krate} {name}"),
        );
        out.push(format!("{relative}:{line_no} fn {name} (run: {command})"));
    }
}

pub fn related_tests(root: &Path, symbols: &[String], limit: usize) -> Vec<String> {
    if symbols.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut files = Vec::new();
    walk(root, root, 0, &mut files);
    files.sort();
    let unique: Vec<String> = symbols
        .iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .cloned()
        .collect();
    let mut out = Vec::new();
    for relative in files {
        if out.len() >= limit {
            break;
        }
        let Ok(source) = fs::read_to_string(root.join(&relative)) else {
            continue;
        };
        let mut found = Vec::new();
        collect_hits(&relative, &source, &unique, &mut found);
        for item in found {
            if out.len() >= limit {
                break;
            }
            if !out.iter().any(|existing| existing == &item) {
                out.push(item);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{parse_fn_name, related_tests};
    use std::fs;

    #[test]
    fn finds_tests_calling_symbols() {
        let root = std::env::temp_dir().join(format!("bpc-tests-links-{}", std::process::id()));
        let tests = root.join("crates").join("demo").join("tests");
        let _ = fs::create_dir_all(&tests);
        let _ = fs::write(
            tests.join("demo_tests.rs"),
            "#[test]\nfn works() {\n    build(1);\n}\n\n#[test]\nfn other() {\n    nothing();\n}\n",
        );
        let found = related_tests(&root, &["build".to_owned()], 4);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("crates/demo/tests/demo_tests.rs:2 fn works"));
        assert!(found[0].contains("cargo test -p demo works"));
        assert_eq!(
            parse_fn_name("pub fn build() -> i64 {"),
            Some("build".to_owned())
        );
        let _ = fs::remove_dir_all(&root);
    }
}
