use crate::workspace::excluded_dir;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Stamp {
    mtime: u128,
    size: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Manifest {
    pub nodes: usize,
    pub files: BTreeMap<String, Stamp>,
}

fn manifest_path(root: &Path) -> PathBuf {
    root.join(".bpc").join("vault.meta")
}

fn stamp(path: &Path) -> Option<Stamp> {
    let meta = fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos());
    Some(Stamp {
        mtime,
        size: meta.len(),
    })
}

fn relevant(rel: &str) -> bool {
    let ext = Path::new(rel).extension().and_then(|value| value.to_str());
    let rust = ext == Some("rs") && rel.starts_with("crates/");
    let bplus = ext == Some("bplus");
    let doc = rel == "CODE_RULES.md"
        || rel == "AGENTS.md"
        || (rel.starts_with("AGENTS/") && ext == Some("md"));
    rust || bplus || doc
}

fn walk(directory: &Path, root: &Path, depth: usize, out: &mut BTreeSet<String>) {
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
            if SKIP_DIRS.contains(&name.as_str()) || name.starts_with('.') || excluded_dir(&path) {
                continue;
            }
            walk(&path, root, depth + 1, out);
            continue;
        }
        let relative = path.strip_prefix(root).unwrap_or(&path);
        let rel = relative.to_string_lossy().replace('\\', "/");
        if relevant(&rel) {
            out.insert(rel);
        }
    }
}

pub fn collect_files(root: &Path) -> BTreeMap<String, Stamp> {
    let mut names = BTreeSet::new();
    walk(root, root, 0, &mut names);
    let mut files = BTreeMap::new();
    for rel in names {
        if let Some(value) = stamp(&root.join(&rel)) {
            files.insert(rel, value);
        }
    }
    files
}

pub fn read_manifest(root: &Path) -> Option<Manifest> {
    let text = fs::read_to_string(manifest_path(root)).ok()?;
    let mut lines = text.lines();
    let header = lines.next()?;
    let nodes = header.strip_prefix("BPVM3 ")?.parse::<usize>().ok()?;
    let mut files = BTreeMap::new();
    for line in lines {
        let mut parts = line.splitn(3, '\t');
        let mtime = parts.next()?.parse::<u128>().ok()?;
        let size = parts.next()?.parse::<u64>().ok()?;
        let rel = parts.next()?.to_owned();
        files.insert(rel, Stamp { mtime, size });
    }
    Some(Manifest { nodes, files })
}

pub fn save_manifest(
    root: &Path,
    files: &BTreeMap<String, Stamp>,
    nodes: usize,
) -> Result<(), String> {
    let path = manifest_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create `{}`: {error}", parent.display()))?;
    }
    let mut text = format!("BPVM3 {nodes}\n");
    for (rel, value) in files {
        let _ = writeln!(&mut text, "{}\t{}\t{rel}", value.mtime, value.size);
    }
    fs::write(&path, text).map_err(|error| format!("cannot write `{}`: {error}", path.display()))
}

pub fn write_manifest(root: &Path, nodes: usize) -> Result<(), String> {
    let files = collect_files(root);
    save_manifest(root, &files, nodes)
}

pub fn changed_paths<'a>(
    previous: &'a Manifest,
    current: &'a BTreeMap<String, Stamp>,
) -> Vec<&'a String> {
    let mut keys: BTreeSet<&String> = previous.files.keys().collect();
    keys.extend(current.keys());
    keys.into_iter()
        .filter(|key| previous.files.get(*key) != current.get(*key))
        .collect()
}

pub fn changed_files(root: &Path) -> Vec<String> {
    let Some(previous) = read_manifest(root) else {
        return Vec::new();
    };
    let current = collect_files(root);
    changed_paths(&previous, &current)
        .into_iter()
        .map(|path| {
            if !previous.files.contains_key(path) {
                format!("+{path}")
            } else if !current.contains_key(path) {
                format!("-{path}")
            } else {
                format!("~{path}")
            }
        })
        .collect()
}
