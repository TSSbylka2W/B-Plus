use crate::model::Vault;
use crate::workspace::{build_vault, default_index_path};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::UNIX_EPOCH;

struct CacheEntry {
    path: PathBuf,
    mtime: u128,
    size: u64,
    vault: Arc<Vault>,
}

fn file_stamp(path: &Path) -> Result<(u128, u64), String> {
    let metadata = fs::metadata(path)
        .map_err(|error| format!("cannot read `{}`: {error}", path.display()))?;
    let mtime = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos());
    Ok((mtime, metadata.len()))
}

fn cache() -> &'static Mutex<Vec<CacheEntry>> {
    static CACHE: OnceLock<Mutex<Vec<CacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Vec::new()))
}

fn builtin_cache() -> &'static Mutex<Option<Arc<Vault>>> {
    static BUILTIN: OnceLock<Mutex<Option<Arc<Vault>>>> = OnceLock::new();
    BUILTIN.get_or_init(|| Mutex::new(None))
}

type RootEntry = (PathBuf, Arc<Vault>);

fn root_cache() -> &'static Mutex<Vec<RootEntry>> {
    static ROOTS: OnceLock<Mutex<Vec<RootEntry>>> = OnceLock::new();
    ROOTS.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn load_index_shared(root: &Path) -> Result<Arc<Vault>, String> {
    let path = default_index_path(root);
    let (mtime, size) = file_stamp(&path)?;
    if let Ok(guard) = cache().lock()
        && let Some(entry) = guard
            .iter()
            .find(|entry| entry.path == path && entry.mtime == mtime && entry.size == size)
    {
        return Ok(Arc::clone(&entry.vault));
    }
    let bytes = fs::read(&path)
        .map_err(|error| format!("cannot read `{}`: {error}", path.display()))?;
    let vault = Arc::new(Vault::from_bytes(&bytes)?);
    if let Ok(mut guard) = cache().lock() {
        guard.retain(|entry| entry.path != path);
        guard.push(CacheEntry {
            path,
            mtime,
            size,
            vault: Arc::clone(&vault),
        });
        if guard.len() > 32 {
            guard.remove(0);
        }
    }
    Ok(vault)
}

pub fn builtin_vault_shared() -> Arc<Vault> {
    if let Ok(guard) = builtin_cache().lock()
        && let Some(vault) = guard.as_ref()
    {
        return Arc::clone(vault);
    }
    let vault = Arc::new(crate::knowledge::builtin_vault());
    if let Ok(mut guard) = builtin_cache().lock() {
        *guard = Some(Arc::clone(&vault));
    }
    vault
}

fn has_local_workspace(root: &Path) -> bool {
    root.join("crates").is_dir() || root.join("std").is_dir() || root.join("AGENTS.md").is_file()
}

pub fn vault_shared_for(root: &Path) -> Arc<Vault> {
    if let Ok(vault) = load_index_shared(root) {
        return vault;
    }
    if !has_local_workspace(root) {
        return builtin_vault_shared();
    }
    let key = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    if let Ok(guard) = root_cache().lock()
        && let Some((_, vault)) = guard.iter().find(|(path, _)| *path == key)
    {
        return Arc::clone(vault);
    }
    let vault = Arc::new(build_vault(root));
    if let Ok(mut guard) = root_cache().lock() {
        guard.retain(|(path, _)| *path != key);
        guard.push((key, Arc::clone(&vault)));
    }
    vault
}

pub fn clear_cache() {
    if let Ok(mut guard) = cache().lock() {
        guard.clear();
    }
    if let Ok(mut guard) = builtin_cache().lock() {
        *guard = None;
    }
    if let Ok(mut guard) = root_cache().lock() {
        guard.clear();
    }
}

#[cfg(test)]
#[path = "cache_tests.rs"]
mod tests;
