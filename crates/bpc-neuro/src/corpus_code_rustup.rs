use super::{CodeDoc, CodeLanguage, MAX_CODE_DOCS, collect_paths, read_doc};
use std::fs;
use std::path::PathBuf;

fn has_macro_call(source: &str) -> bool {
    let bytes = source.as_bytes();
    let mut index = 0_usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if !(byte.is_ascii_alphabetic() || byte == b'_') {
            index = index.saturating_add(1);
            continue;
        }
        let start = index;
        while index < bytes.len()
            && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_')
        {
            index = index.saturating_add(1);
        }
        if bytes.get(index).copied() != Some(b'!') {
            continue;
        }
        let next = bytes.get(index.saturating_add(1)).copied().unwrap_or(0);
        let opens = matches!(next, b'(' | b'[' | b'{') || next.is_ascii_whitespace();
        let name = source.get(start..index).unwrap_or("");
        if opens && !name.is_empty() && name != "macro_rules" {
            return true;
        }
    }
    false
}

fn clean_rust_std(source: &str) -> bool {
    !source.contains("unsafe")
        && !source.contains("macro_rules!")
        && !source.contains("macro ")
        && !has_macro_call(source)
}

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
            if !clean_rust_std(&doc.source) {
                continue;
            }
            docs.push(CodeDoc {
                path: format!("rustup/{}", doc.path),
                ..doc
            });
        }
    }
}
