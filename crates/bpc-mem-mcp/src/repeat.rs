use bpc_vault::{TreeEntry, Vault, parse_tree_header, query_identifiers};
use std::collections::BTreeSet;

pub fn repeat_key(query: &str) -> String {
    let mut words: Vec<String> = query
        .split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
        .map(str::to_ascii_lowercase)
        .filter(|word| !word.is_empty())
        .collect();
    words.sort();
    words.dedup();
    words.join(" ")
}

fn file_stem(path: &str) -> String {
    let base = path.rsplit_once('/').map_or(path, |(_, name)| name);
    base.split_once('.')
        .map_or(base, |(stem, _)| stem)
        .to_owned()
}

fn parent_dir(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn all_entries(vault: &Vault) -> Vec<TreeEntry> {
    let mut entries = Vec::new();
    for node in &vault.nodes {
        if !node.id.starts_with("tree-project-") {
            continue;
        }
        for line in node.body.lines() {
            if let Some(entry) = parse_tree_header(line) {
                entries.push(entry);
            }
        }
    }
    entries
}

fn matched_entries<'a>(entries: &'a [TreeEntry], targets: &[String]) -> Vec<&'a TreeEntry> {
    entries
        .iter()
        .filter(|entry| {
            let path = entry.path.to_lowercase();
            let signatures = entry.signatures.join("\n").to_lowercase();
            targets.iter().any(|target| {
                path.contains(target.as_str()) || signatures.contains(target.as_str())
            })
        })
        .collect()
}

fn caller_paths(entry: &TreeEntry, out: &mut BTreeSet<String>) {
    for item in entry.called_by.split(';') {
        let Some((_, rest)) = item.split_once('@') else {
            continue;
        };
        let path = rest.rsplit_once(':').map_or(rest, |(path, _)| path);
        if !path.is_empty() {
            out.insert(path.to_owned());
        }
    }
}

fn call_names(entry: &TreeEntry, out: &mut BTreeSet<String>) {
    for part in entry.calls.split(';') {
        let Some((_, callees)) = part.split_once('>') else {
            continue;
        };
        for callee in callees.split(',') {
            let name = callee.split_once('@').map_or(callee, |(name, _)| name);
            let name = name.trim();
            if !name.is_empty() {
                out.insert(name.to_owned());
            }
        }
    }
}

fn import_tokens(entry: &TreeEntry, out: &mut BTreeSet<String>) {
    for token in entry
        .imports
        .split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '/'))
    {
        let cleaned = token.trim_matches('/');
        if cleaned.chars().count() < 3 {
            continue;
        }
        let lower = cleaned.to_lowercase();
        out.insert(lower.clone());
        if let Some((_, base)) = lower.rsplit_once('/')
            && base.chars().count() >= 3
        {
            out.insert(base.to_owned());
        }
    }
}

pub fn signature_fn_name(signature: &str) -> Option<&str> {
    let (_, rest) = signature.split_once("fn ")?;
    let end = rest.find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))?;
    rest.get(..end)
}

pub fn neighbor_query(vault: &Vault, query: &str) -> Option<String> {
    let identifiers = query_identifiers(query);
    let mut targets = identifiers;
    if targets.is_empty() {
        let mut current = String::new();
        for ch in query.chars() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                current.push(ch.to_ascii_lowercase());
            } else if current.len() >= 3 {
                targets.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
        }
        if current.len() >= 3 {
            targets.push(current);
        }
    }
    if targets.is_empty() {
        return None;
    }
    let entries = all_entries(vault);
    let matched = matched_entries(&entries, &targets);
    if matched.is_empty() {
        return None;
    }
    let matched_paths: BTreeSet<String> = matched.iter().map(|entry| entry.path.clone()).collect();
    let dirs: BTreeSet<String> = matched
        .iter()
        .map(|entry| parent_dir(&entry.path).to_owned())
        .collect();
    let mut link_paths = BTreeSet::new();
    let mut callees = BTreeSet::new();
    let mut imports = BTreeSet::new();
    for entry in &matched {
        caller_paths(entry, &mut link_paths);
        call_names(entry, &mut callees);
        import_tokens(entry, &mut imports);
    }
    let matched_stems: Vec<String> = matched
        .iter()
        .map(|entry| file_stem(&entry.path).to_lowercase())
        .collect();
    let mut neighbors: Vec<(u8, String)> = Vec::new();
    for entry in &entries {
        if matched_paths.contains(&entry.path) {
            continue;
        }
        let stem = file_stem(&entry.path);
        let lower = stem.to_lowercase();
        if lower.is_empty()
            || targets.iter().any(|target| target == &lower)
            || matched_stems.iter().any(|target| target == &lower)
        {
            continue;
        }
        let sibling = dirs.contains(parent_dir(&entry.path));
        let linked = link_paths.contains(&entry.path);
        let imported = imports.contains(&lower)
            || imports
                .iter()
                .any(|token| token == &entry.path.to_lowercase());
        let called = callees.iter().any(|name| {
            entry
                .signatures
                .iter()
                .filter_map(|sig| signature_fn_name(sig))
                .any(|candidate| candidate == name)
        });
        let shared = matched_stems
            .iter()
            .map(|target| common_prefix_len(target, &lower))
            .max()
            .unwrap_or(0);
        let priority = if linked {
            0_u8
        } else if imported || called {
            1
        } else if sibling && shared >= 4 {
            2
        } else if sibling {
            3
        } else {
            continue;
        };
        neighbors.push((priority, lower));
    }
    neighbors.sort();
    neighbors.dedup();
    let chosen: Vec<String> = neighbors
        .into_iter()
        .map(|(_, name)| name)
        .take(8)
        .collect();
    if chosen.is_empty() {
        return None;
    }
    Some(chosen.join(" "))
}

fn common_prefix_len(left: &str, right: &str) -> usize {
    left.chars()
        .zip(right.chars())
        .take_while(|(a, b)| a == b)
        .count()
}

#[cfg(test)]
mod tests {
    use super::{neighbor_query, repeat_key};
    use bpc_vault::build_vault;
    use std::path::PathBuf;

    fn workspace_root() -> PathBuf {
        let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        root.pop();
        root.pop();
        root
    }

    #[test]
    fn repeated_query_switches_to_crate_neighbors() {
        let root = workspace_root();
        let vault = build_vault(&root);
        let neighbors = neighbor_query(&vault, "emit_vector_simd_ops");
        assert!(neighbors.is_some());
        if let Some(text) = neighbors {
            assert_ne!(text, "");
            assert!(text.contains("emit_vector_simd"), "{text}");
            assert!(
                !text
                    .split_whitespace()
                    .any(|item| item == "emit_vector_simd_ops")
            );
        }
        assert_eq!(repeat_key("alpha beta"), repeat_key("beta alpha"));
    }
}
