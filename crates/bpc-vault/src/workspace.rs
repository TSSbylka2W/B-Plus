use crate::knowledge::builtin_vault;
use crate::model::{MAX_NODES, Node, Vault};
use std::fs;
use std::path::{Path, PathBuf};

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
const MAX_SCAN_DEPTH: usize = 4;

pub fn default_index_path(root: &Path) -> PathBuf {
    root.join(".bpc").join("vault.idx")
}

fn node_id(path: &Path, root: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    let mut id = String::from("src-");
    for ch in relative.to_string_lossy().chars() {
        if ch.is_ascii_alphanumeric() {
            id.push(ch.to_ascii_lowercase());
        } else if !id.ends_with('-') {
            id.push('-');
        }
    }
    id.trim_end_matches('-').to_owned()
}

fn summarize_functions(source: &str) -> String {
    let mut names = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim_start();
        let rest = trimmed
            .strip_prefix("pure fn ")
            .or_else(|| trimmed.strip_prefix("pub fn "))
            .or_else(|| trimmed.strip_prefix("fn "));
        let Some(rest) = rest else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
            .collect();
        if !name.is_empty() {
            names.push(name);
        }
    }
    names.sort();
    names.dedup();
    if names.is_empty() {
        "none".to_owned()
    } else {
        names.join(", ")
    }
}

fn source_body(relative: &Path, source: &str) -> String {
    let symbols = summarize_functions(source);
    let preview: String = source
        .chars()
        .filter(|ch| *ch != '\r')
        .take(700)
        .collect::<String>()
        .replace('\n', " ");
    format!(
        "path: {}\nfunctions: {symbols}\nsource preview:\n{preview}",
        relative.display()
    )
}

fn scan_dir(root: &Path, directory: &Path, depth: usize, vault: &mut Vault, visited: &mut usize) {
    if depth > MAX_SCAN_DEPTH || *visited >= MAX_NODES {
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
        if *visited >= MAX_NODES {
            return;
        }
        let name = path
            .file_name()
            .map_or_default(|value| value.to_string_lossy().into_owned());
        if path.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) || name.starts_with('.') {
                continue;
            }
            scan_dir(root, &path, depth + 1, vault, visited);
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("bplus") {
            continue;
        }
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.len() > MAX_FILE_BYTES {
            continue;
        }
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        let relative = path.strip_prefix(root).unwrap_or(&path);
        let id = node_id(&path, root);
        let title = relative.to_string_lossy().into_owned();
        let tags = ["source", "bplus", "project"];
        let body = source_body(relative, &source);
        if vault.insert(Node::new(&id, 7, &title, &tags, &body)) {
            *visited += 1;
        }
    }
}

pub fn scan_workspace(root: &Path, vault: &mut Vault) -> usize {
    let before = vault.nodes.len();
    let mut visited = 0_usize;
    let remaining = MAX_NODES.saturating_sub(before);
    let _ = &remaining;
    scan_dir(root, root, 0, vault, &mut visited);
    vault.nodes.len().saturating_sub(before)
}

pub fn build_vault(root: &Path) -> Vault {
    let mut vault = builtin_vault();
    let _ = scan_workspace(root, &mut vault);
    vault
}

pub fn index_workspace(root: &Path) -> Result<(PathBuf, usize), String> {
    let vault = build_vault(root);
    let path = default_index_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create `{}`: {error}", parent.display()))?;
    }
    fs::write(&path, vault.to_bytes())
        .map_err(|error| format!("cannot write `{}`: {error}", path.display()))?;
    Ok((path, vault.nodes.len()))
}

pub fn load_index(root: &Path) -> Result<Vault, String> {
    let path = default_index_path(root);
    let bytes =
        fs::read(&path).map_err(|error| format!("cannot read `{}`: {error}", path.display()))?;
    Vault::from_bytes(&bytes)
}

#[cfg(test)]
mod tests {
    use super::{build_vault, index_workspace, load_index};
    use crate::{QueryOptions, query};
    use std::fs;

    #[test]
    fn index_and_query_roundtrip() {
        let root = std::env::temp_dir().join(format!("bpc-vault-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&root);
        let _ = fs::write(
            root.join("sample.bplus"),
            "pure fn widget_count(value: i64) -> i64 { return value + 1 }\n",
        );
        let indexed = index_workspace(&root);
        assert!(indexed.is_ok());
        if let Ok((path, count)) = indexed {
            assert!(path.exists());
            assert!(count > 30);
        }
        let loaded = load_index(&root);
        assert!(loaded.is_ok());
        if let Ok(vault) = loaded {
            let slice = query(&vault, "widget_count", QueryOptions::default());
            assert!(
                slice.text.contains("widget_count")
                    || slice.selected.iter().any(|id| id.contains("sample"))
            );
        }
        let live = build_vault(&root);
        assert_ne!(live.nodes.len(), 0);
        let _ = fs::remove_dir_all(&root);
    }
}
