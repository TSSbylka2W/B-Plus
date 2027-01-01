use crate::verify_pool_types::CodeLanguage;
use crate::{NeuroError, Result};
use std::fs;
use std::path::{Path, PathBuf};

#[path = "corpus_code_rustup.rs"]
mod rustup;
use rustup::collect_rustup_std;

pub const MAX_CODE_FILE_BYTES: u64 = 1_048_576;
pub const MAX_CODE_DOCS: usize = 65_536;
pub const MAX_CODE_DEPTH: usize = 8;
const SKIP_DIRS: [&str; 8] = [
    "target",
    ".git",
    ".bpc",
    "node_modules",
    "archive",
    "fuzz",
    "dist",
    "build",
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CodeDoc {
    pub path: String,
    pub language: CodeLanguage,
    pub source: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CodeCorpus {
    pub docs: Vec<CodeDoc>,
}

impl CodeCorpus {
    pub fn rust_docs(&self) -> usize {
        self.docs
            .iter()
            .filter(|doc| doc.language == CodeLanguage::Rust)
            .count()
    }

    pub fn bplus_docs(&self) -> usize {
        self.docs
            .iter()
            .filter(|doc| doc.language == CodeLanguage::BPlus)
            .count()
    }

    pub fn total_bytes(&self) -> usize {
        self.docs.iter().map(|doc| doc.source.len()).sum()
    }
}

fn skip_name(name: &str) -> bool {
    SKIP_DIRS.contains(&name) || name.starts_with('.')
}

fn collect_paths(directory: &Path, depth: usize, language: CodeLanguage, out: &mut Vec<PathBuf>) {
    if depth > MAX_CODE_DEPTH || out.len() >= MAX_CODE_DOCS {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    for path in paths {
        if out.len() >= MAX_CODE_DOCS {
            return;
        }
        let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if path.is_dir() {
            if skip_name(name) {
                continue;
            }
            collect_paths(&path, depth.saturating_add(1), language, out);
            continue;
        }
        let extension = match language {
            CodeLanguage::Rust => "rs",
            CodeLanguage::BPlus => "bplus",
        };
        if path.extension().and_then(|value| value.to_str()) == Some(extension) {
            out.push(path);
        }
    }
}

fn relative_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn read_doc(root: &Path, path: &Path, language: CodeLanguage) -> Option<CodeDoc> {
    let metadata = fs::metadata(path).ok()?;
    if metadata.len() == 0 || metadata.len() > MAX_CODE_FILE_BYTES {
        return None;
    }
    let source = fs::read_to_string(path).ok()?;
    if source.trim().is_empty() {
        return None;
    }
    Some(CodeDoc {
        path: relative_path(root, path),
        language,
        source,
    })
}

fn collect_root(
    label_root: &Path,
    directory: &Path,
    language: CodeLanguage,
    docs: &mut Vec<CodeDoc>,
) {
    if docs.len() >= MAX_CODE_DOCS {
        return;
    }
    let mut paths = Vec::new();
    collect_paths(directory, 0, language, &mut paths);
    paths.sort();
    paths.dedup();
    for path in paths {
        if docs.len() >= MAX_CODE_DOCS {
            return;
        }
        if let Some(mut doc) = read_doc(label_root, &path, language) {
            if label_root != directory {
                doc.path = relative_path(label_root, &path);
            }
            if language == CodeLanguage::BPlus
                && !crate::verify_bplus::verify_bplus(&doc.path, &doc.source).is_empty()
            {
                continue;
            }
            docs.push(doc);
        }
    }
}

fn extra_roots(extras: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = extras.to_vec();
    if let Ok(value) = std::env::var("BPC_NEURO_CORPUS_EXTRA") {
        for item in value.split(';') {
            let trimmed = item.trim();
            if !trimmed.is_empty() {
                out.push(PathBuf::from(trimmed));
            }
        }
    }
    out
}

fn doc_priority(path: &str) -> u8 {
    let normalized = path.replace('\\', "/");
    if normalized.starts_with("corpus/math_laws/") {
        0
    } else if normalized.starts_with("corpus/math_mastery/") {
        1
    } else if normalized.starts_with("rustup/") {
        2
    } else if normalized.starts_with("corpus/bilingual/") {
        3
    } else {
        4
    }
}

pub fn load_code_corpus_with_extra(root: &Path, extras: &[PathBuf]) -> Result<CodeCorpus> {
    if !root.is_dir() {
        return Err(NeuroError::Io(format!(
            "corpus root is not a directory: {}",
            root.display()
        )));
    }
    let mut docs = Vec::new();
    let crates = root.join("crates");
    if crates.is_dir() {
        collect_root(root, &crates, CodeLanguage::Rust, &mut docs);
    }
    if crates.is_dir() && root.join("Cargo.toml").is_file() {
        collect_rustup_std(&mut docs);
    }
    for directory in [
        "std",
        "examples",
        "tests/e2e/sources",
        "corpus/generated",
        "corpus/math_laws",
        "corpus/math_mastery",
        "corpus/bilingual",
    ] {
        let path = root.join(directory);
        if path.is_dir() {
            collect_root(root, &path, CodeLanguage::BPlus, &mut docs);
            collect_root(root, &path, CodeLanguage::Rust, &mut docs);
        }
    }
    for extra in extra_roots(extras) {
        if !extra.is_dir() {
            continue;
        }
        let mut extra_docs = Vec::new();
        collect_root(&extra, &extra, CodeLanguage::BPlus, &mut extra_docs);
        for doc in extra_docs {
            if docs.len() >= MAX_CODE_DOCS {
                break;
            }
            docs.push(doc);
        }
    }
    docs.sort_by(|left, right| {
        doc_priority(&left.path)
            .cmp(&doc_priority(&right.path))
            .then_with(|| left.path.cmp(&right.path))
    });
    docs.dedup_by(|left, right| left.path == right.path);
    Ok(CodeCorpus { docs })
}

pub fn load_code_corpus(root: &Path) -> Result<CodeCorpus> {
    load_code_corpus_with_extra(root, &[])
}

#[cfg(test)]
mod tests {
    use super::{CodeLanguage, load_code_corpus_with_extra};
    use std::fs;

    #[test]
    fn loads_rust_and_bplus_sources_and_ignores_junk() {
        let root = std::env::temp_dir().join(format!("bpc-code-corpus-{}", std::process::id()));
        let _ = fs::create_dir_all(root.join("crates/demo/src"));
        let _ = fs::create_dir_all(root.join("std"));
        let _ = fs::create_dir_all(root.join("crates/demo/target"));
        let _ = fs::write(
            root.join("crates/demo/src/lib.rs"),
            "pub fn add(left: i64, right: i64) -> i64 { left + right }\n",
        );
        let _ = fs::write(
            root.join("std/base.bplus"),
            "fn base() -> i64 { return 1 }\n",
        );
        let _ = fs::write(root.join("crates/demo/target/skip.rs"), "fn junk() {}\n");
        let corpus = load_code_corpus_with_extra(&root, &[]).expect("corpus");
        assert_eq!(corpus.rust_docs(), 1);
        assert_eq!(corpus.bplus_docs(), 1);
        assert!(
            corpus
                .docs
                .iter()
                .any(|doc| doc.language == CodeLanguage::Rust)
        );
        assert!(corpus.docs.iter().all(|doc| !doc.path.contains("target")));
        let _ = fs::remove_dir_all(&root);
    }
}
