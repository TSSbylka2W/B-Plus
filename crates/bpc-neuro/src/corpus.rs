use crate::Result;
use std::fs;
use std::path::{Path, PathBuf};

pub const CORPUS_DIRS: [&str; 5] = ["std", "examples", "tests", "demo/errors", "demo/fixed"];
pub const STRICT_CRATE_DIR: &str = "crates/bpc-strict";
const SKIP_DIRS: [&str; 7] = [
    "target",
    ".git",
    ".bpc",
    "node_modules",
    "archive",
    "fuzz",
    "dist",
];
const MAX_FILE_BYTES: u64 = 65_536;
const MAX_FILES: usize = 4096;
const MAX_DEPTH: usize = 8;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CorpusDoc {
    pub path: String,
    pub layer: u8,
    pub source: String,
    pub broken: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Corpus {
    pub docs: Vec<CorpusDoc>,
}

impl Corpus {
    pub fn sources(&self) -> Vec<String> {
        self.docs.iter().map(|doc| doc.source.clone()).collect()
    }

    pub fn valid_sources(&self) -> Vec<String> {
        self.docs
            .iter()
            .filter(|doc| !doc.broken)
            .map(|doc| doc.source.clone())
            .collect()
    }

    pub fn broken_docs(&self) -> impl Iterator<Item = &CorpusDoc> {
        self.docs.iter().filter(|doc| doc.broken)
    }
}

fn relative_string(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative.to_string_lossy().replace('\\', "/")
}

fn layer_for(relative: &str) -> u8 {
    if relative.starts_with("std/") {
        return 1;
    }
    if relative.starts_with("tests/") {
        return 6;
    }
    if relative.starts_with("examples/") || relative.starts_with("demo/fixed/") {
        return 7;
    }
    if relative.starts_with("demo/errors/") || relative.starts_with("crates/bpc-strict/") {
        return 3;
    }
    if relative.starts_with("crates/") {
        return 1;
    }
    1
}

fn collect_files(directory: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_DEPTH || out.len() >= MAX_FILES {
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
        if out.len() >= MAX_FILES {
            return;
        }
        let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if path.is_dir() {
            if SKIP_DIRS.contains(&name) {
                continue;
            }
            collect_files(&path, depth.saturating_add(1), out);
            continue;
        }
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        let is_bplus = extension == "bplus";
        let is_crate_rs = extension == "rs" && path.to_string_lossy().contains("crates");
        if is_bplus || is_crate_rs {
            out.push(path);
        }
    }
}

fn read_doc(root: &Path, path: &Path) -> Option<CorpusDoc> {
    let metadata = fs::metadata(path).ok()?;
    if metadata.len() > MAX_FILE_BYTES {
        return None;
    }
    let source = fs::read_to_string(path).ok()?;
    if source.is_empty() {
        return None;
    }
    let relative = relative_string(root, path);
    let broken = relative.starts_with("demo/errors/");
    Some(CorpusDoc {
        layer: layer_for(&relative),
        path: relative,
        source,
        broken,
    })
}

fn collect_workspace_docs(root: &Path, docs: &mut Vec<CorpusDoc>) {
    let mut files = Vec::new();
    for relative in CORPUS_DIRS {
        let directory = root.join(relative);
        if directory.is_dir() {
            collect_files(&directory, 0, &mut files);
        }
    }
    let strict = root.join(STRICT_CRATE_DIR);
    if strict.is_dir() {
        collect_files(&strict, 0, &mut files);
    }
    let crates = root.join("crates");
    if crates.is_dir() {
        collect_files(&crates, 0, &mut files);
    }
    files.sort();
    files.dedup();
    for path in files {
        if let Some(doc) = read_doc(root, &path) {
            docs.push(doc);
        }
    }
}

fn collect_vault_docs(docs: &mut Vec<CorpusDoc>) {
    let vault = bpc_vault::builtin_vault();
    for node in &vault.nodes {
        let source = format!("{}\n{}", node.title, node.body);
        docs.push(CorpusDoc {
            path: format!("vault://{}", node.id),
            layer: node.layer,
            source,
            broken: false,
        });
    }
}

pub fn load_workspace(root: &Path) -> Result<Corpus> {
    let mut docs = Vec::new();
    collect_workspace_docs(root, &mut docs);
    collect_vault_docs(&mut docs);
    docs.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(Corpus { docs })
}

#[cfg(test)]
mod tests {
    use super::{CorpusDoc, layer_for, load_workspace};

    #[test]
    fn layers_follow_seven_axis_contract() {
        assert_eq!(layer_for("std/vault.bplus"), 1);
        assert_eq!(layer_for("tests/a.bplus"), 6);
        assert_eq!(layer_for("examples/a.bplus"), 7);
        assert_eq!(layer_for("demo/errors/a.bplus"), 3);
        assert_eq!(layer_for("demo/fixed/a.bplus"), 7);
        assert_eq!(layer_for("crates/bpc-strict/src/lib.rs"), 3);
    }

    #[test]
    fn corpus_docs_keep_source_and_flags() {
        let doc = CorpusDoc {
            path: "demo/errors/e.bplus".to_owned(),
            layer: 3,
            source: "fn main() {}".to_owned(),
            broken: true,
        };
        assert!(doc.broken);
    }

    #[test]
    fn workspace_corpus_contains_vault_rules() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(std::path::Path::parent)
            .unwrap_or_else(|| std::path::Path::new("."));
        let corpus = load_workspace(root).expect("load corpus");
        assert!(
            corpus
                .docs
                .iter()
                .any(|doc| doc.path.starts_with("vault://"))
        );
        assert_ne!(corpus.docs.len(), 0);
    }
}
