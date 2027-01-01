use crate::text::clip_chars;
use std::fmt::Write as _;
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
const MAX_FILE_BYTES: u64 = 400_000;
const MAX_SEARCH_CHARS: usize = 12_000;
const CONTEXT_LINES: usize = 2;
const DEFAULT_HITS: usize = 20;
const MAX_HITS: usize = 60;
const MAX_LINE_CHARS: usize = 220;

fn searchable(name: &str) -> bool {
    matches!(
        Path::new(name).extension().and_then(|value| value.to_str()),
        Some("rs" | "bplus" | "md")
    )
}

fn walk(directory: &Path, root: &Path, depth: usize, out: &mut Vec<String>) {
    if depth > MAX_DEPTH {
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
        if !searchable(&name) {
            continue;
        }
        let meta = fs::metadata(&path).ok();
        if meta.is_some_and(|value| value.len() > MAX_FILE_BYTES) {
            continue;
        }
        let relative = path.strip_prefix(root).unwrap_or(&path);
        out.push(relative.to_string_lossy().replace('\\', "/"));
    }
}

fn scope_filter(scope: Option<&str>) -> Option<String> {
    let raw = scope?.trim().replace('\\', "/");
    let cleaned = raw.trim_start_matches("./").trim_matches('/').to_owned();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

fn append_match(out: &mut String, rel: &str, lines: &[&str], line_no: usize, last: &mut usize) {
    let start = line_no.saturating_sub(CONTEXT_LINES).max(1);
    let end = (line_no + CONTEXT_LINES).min(lines.len());
    let begin = start.max(*last + 1);
    if begin > start {
        let _ = writeln!(out, "--");
    }
    for current in begin..=end {
        let Some(raw) = lines.get(current - 1) else {
            continue;
        };
        let marker = if current == line_no { '>' } else { ' ' };
        let _ = writeln!(
            out,
            "{marker} {rel}:{current}: {}",
            clip_chars(raw, MAX_LINE_CHARS)
        );
    }
    *last = end;
}

pub fn search_code(
    root: &Path,
    query: &str,
    scope: Option<&str>,
    limit: Option<usize>,
    ignore_case: bool,
) -> String {
    let needle = query.trim();
    if needle.is_empty() {
        return "search query must not be empty".to_owned();
    }
    let lower_needle = needle.to_lowercase();
    let max_hits = limit.unwrap_or(DEFAULT_HITS).clamp(1, MAX_HITS);
    let scope = scope_filter(scope);
    let mut files = Vec::new();
    walk(root, root, 0, &mut files);
    files.sort();
    let mut hits = 0_usize;
    let mut file_count = 0_usize;
    let mut body = String::new();
    for rel in files {
        if hits >= max_hits {
            break;
        }
        if let Some(prefix) = &scope
            && !rel.starts_with(prefix.as_str())
        {
            continue;
        }
        let Ok(text) = fs::read_to_string(root.join(&rel)) else {
            continue;
        };
        let prefilter = if ignore_case {
            text.to_lowercase().contains(&lower_needle)
        } else {
            text.contains(needle)
        };
        if !prefilter {
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        let matched: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, line)| {
                if ignore_case {
                    line.to_lowercase().contains(&lower_needle)
                } else {
                    line.contains(needle)
                }
            })
            .map(|(index, _)| index + 1)
            .collect();
        if matched.is_empty() {
            continue;
        }
        file_count += 1;
        let _ = writeln!(body, "== {rel} ({} hits)", matched.len());
        let mut last = 0_usize;
        for line_no in matched {
            if hits >= max_hits {
                break;
            }
            if body.chars().count() >= MAX_SEARCH_CHARS {
                break;
            }
            append_match(&mut body, &rel, &lines, line_no, &mut last);
            hits += 1;
        }
        if body.chars().count() >= MAX_SEARCH_CHARS {
            break;
        }
    }
    if hits == 0 {
        return format!("no matches for `{needle}`");
    }
    let header = format!("SEARCH `{needle}`: {hits} hit(s) in {file_count} file(s)");
    clip_chars(&format!("{header}\n{body}"), MAX_SEARCH_CHARS)
}

fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti, mut star, mut mark) = (0_usize, 0_usize, None, 0_usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            pi += 1;
            mark = ti;
        } else if let Some(position) = star {
            pi = position + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn matches_pattern(rel: &str, pattern: Option<&str>) -> bool {
    let Some(raw) = pattern.map(str::trim).filter(|value| !value.is_empty()) else {
        return true;
    };
    let normalized = raw.replace('\\', "/");
    if normalized.contains('/') {
        glob_match(&normalized, rel)
    } else {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        glob_match(&normalized, name)
    }
}

mod codesearch_ext1;
pub use self::codesearch_ext1::*;

#[cfg(test)]
mod tests {
    use super::{list_files, search_code};
    use std::fs;

    #[test]
    fn finds_literal_matches_with_numbered_context_and_scope() {
        let root = std::env::temp_dir().join(format!("bpc-search-test-{}", std::process::id()));
        let src = root.join("crates").join("demo").join("src");
        let _ = fs::create_dir_all(&src);
        let _ = fs::write(
            src.join("lib.rs"),
            "pub fn alpha() -> i64 {\n    let x = 1;\n    beta(x)\n}\n",
        );
        let _ = fs::write(root.join("other.rs"), "fn beta(x: i64) -> i64 { x }\n");
        let text = search_code(&root, "beta", Some("crates/demo"), Some(5), false);
        assert!(text.contains("SEARCH `beta`"), "{text}");
        assert!(text.contains("crates/demo/src/lib.rs:3:"), "{text}");
        assert!(
            text.contains('L') || text.contains("> crates/demo/src/lib.rs:3:"),
            "{text}"
        );
        assert!(text.contains("crates/demo/src/lib.rs:2:"), "{text}");
        assert!(!text.contains("other.rs"), "{text}");
        let all = search_code(&root, "alpha", None, None, false);
        assert!(
            all.contains("crates/demo/src/lib.rs") && all.contains("pub fn alpha"),
            "{all}"
        );
        let insensitive = search_code(&root, "ALPHA", None, None, true);
        assert!(insensitive.contains("pub fn alpha"), "{insensitive}");
        let none = search_code(&root, "missing_symbol_xyz", None, None, false);
        assert_eq!(none, "no matches for `missing_symbol_xyz`");
        let listed = list_files(&root, Some("crates"), Some("*.rs"), Some(10));
        assert!(
            listed.contains("crates/demo/src/lib.rs [lines=4]"),
            "{listed}"
        );
        assert!(!listed.contains("other.rs"), "{listed}");
        let _ = fs::remove_dir_all(&root);
    }
}
