use super::{CodeDoc, CodeLanguage, MAX_CODE_DOCS, MAX_CODE_FILE_BYTES, collect_paths, read_doc};
use std::fs;
use std::path::PathBuf;

fn rustup_library() -> Option<PathBuf> {
    let home = std::env::var("RUSTUP_HOME")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("USERPROFILE")
                .ok()
                .map(|value| PathBuf::from(value).join(".rustup"))
        })
        .or_else(|| std::env::var("HOME").ok().map(|value| PathBuf::from(value).join(".rustup")))?;
    let toolchains = home.join("toolchains");
    let mut entries: Vec<PathBuf> = fs::read_dir(&toolchains)
        .ok()?
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    for entry in entries {
        let library = entry
            .join("lib")
            .join("rustlib")
            .join("src")
            .join("rust")
            .join("library");
        if library.join("std").join("src").is_dir() {
            return Some(library);
        }
    }
    None
}

fn keyword_fn_offset(line: &str) -> Option<usize> {
    let code = line.split("//").next().unwrap_or("");
    let bytes = code.as_bytes();
    let mut index = 0_usize;
    while index + 2 <= bytes.len() {
        if bytes.get(index..index + 2) != Some(b"fn") {
            index += 1;
            continue;
        }
        let before_ok = index == 0
            || !(bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_');
        let after_ok = bytes
            .get(index + 2)
            .is_some_and(|byte| byte.is_ascii_whitespace());
        if before_ok && after_ok {
            return Some(index);
        }
        index += 2;
    }
    None
}

fn char_literal(bytes: &[u8], index: usize) -> bool {
    let Some(&next) = bytes.get(index.saturating_add(1)) else {
        return false;
    };
    if next == b'\\' {
        return true;
    }
    bytes.get(index.saturating_add(2)) == Some(&b'\'')
}

fn matching_end(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 0_i32;
    let mut opened = false;
    let mut quote = 0_u8;
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes.get(index).copied().unwrap_or(0);
        if quote != 0 {
            if byte == b'\\' {
                index = index.saturating_add(2);
                continue;
            }
            if byte == quote {
                quote = 0;
            }
            index += 1;
            continue;
        }
        match byte {
            b'"' => quote = b'"',
            b'\'' if char_literal(bytes, index) => quote = b'\'',
            b'{' => {
                depth = depth.saturating_add(1);
                opened = true;
            }
            b'}' if opened => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(index.saturating_add(1));
                }
            }
            b';' if !opened => return None,
            _ => {}
        }
        index += 1;
    }
    None
}

fn test_ranges(source: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut offset = 0_usize;
    while let Some(relative) = source.get(offset..).and_then(|tail| tail.find("#[cfg(test)]")) {
        let start = offset.saturating_add(relative);
        let after = start.saturating_add("#[cfg(test)]".len());
        let tail = source.get(after..).unwrap_or("");
        let Some(delim) = tail.find(['{', ';']) else {
            break;
        };
        let position = after.saturating_add(delim);
        if tail.as_bytes().get(delim) == Some(&b'{')
            && let Some(end) = matching_end(source, position)
        {
            out.push((start, end));
            offset = end;
            continue;
        }
        offset = after.saturating_add(1);
    }
    out
}

fn inside_ranges(ranges: &[(usize, usize)], offset: usize) -> bool {
    ranges
        .iter()
        .any(|(start, end)| offset >= *start && offset < *end)
}

fn extract_functions(source: &str) -> Vec<String> {
    let ranges = test_ranges(source);
    let mut out = Vec::new();
    let mut offset = 0_usize;
    for line in source.split_inclusive('\n') {
        if let Some(position) = keyword_fn_offset(line) {
            let start = offset.saturating_add(position);
            if inside_ranges(&ranges, start) {
                offset = offset.saturating_add(line.len());
                continue;
            }
            if let Some(end) = matching_end(source, start) {
                if let Some(snippet) = source.get(start..end) {
                    if !snippet.contains("unsafe")
                        && !snippet.contains("macro_rules!")
                        && !snippet.contains("#[test]")
                        && snippet.len() <= usize::try_from(MAX_CODE_FILE_BYTES).unwrap_or(0)
                    {
                        out.push(snippet.to_owned());
                    }
                }
            }
        }
        offset = offset.saturating_add(line.len());
    }
    out
}

pub(super) fn collect_rustup_std(docs: &mut Vec<CodeDoc>) {
    let Some(library) = rustup_library() else {
        return;
    };
    for name in ["std", "core", "alloc"] {
        if docs.len() >= MAX_CODE_DOCS {
            return;
        }
        let directory = library.join(name).join("src");
        if !directory.is_dir() {
            continue;
        }
        let mut paths = Vec::new();
        collect_paths(&directory, 0, CodeLanguage::Rust, &mut paths);
        paths.sort();
        paths.dedup();
        for path in paths {
            if docs.len() >= MAX_CODE_DOCS {
                return;
            }
            let Some(doc) = read_doc(&library, &path, CodeLanguage::Rust) else {
                continue;
            };
            for (index, snippet) in extract_functions(&doc.source).into_iter().enumerate() {
                if docs.len() >= MAX_CODE_DOCS {
                    return;
                }
                docs.push(CodeDoc {
                    path: format!("rustup/{}/{}/fn{index}", name, doc.path),
                    language: CodeLanguage::Rust,
                    source: snippet,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::extract_functions;

    #[test]
    fn extracts_clean_functions_from_source() {
        let source = "pub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\nfn skip() { unsafe {} }\n";
        let items = extract_functions(source);
        assert_eq!(items.len(), 1);
        assert!(items[0].starts_with("fn add"));
        assert!(items[0].contains("a + b"));
    }
}
