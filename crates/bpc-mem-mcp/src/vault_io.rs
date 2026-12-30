use bpc_vault::{
    Vault, build_vault, default_index_path, load_index, long_file_warnings, sync_if_stale,
    sync_tree, write_index_file,
};
use std::path::{Path, PathBuf};

pub fn vault_root() -> PathBuf {
    if let Some(root) = std::env::var_os("BPC_VAULT_ROOT").filter(|value| !value.is_empty()) {
        return PathBuf::from(root);
    }
    let current = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if default_index_path(&current).exists() {
        return current;
    }
    let fallback = std::env::current_exe().ok().and_then(|path| {
        path.parent()
            .and_then(Path::parent)
            .and_then(Path::parent)
            .filter(|root| default_index_path(root).exists())
            .map(Path::to_path_buf)
    });
    fallback.unwrap_or(current)
}

pub fn startup_sync() {
    let root = vault_root();
    let _ = sync_if_stale(&root);
}

pub fn open_vault(root: &Path) -> Vault {
    load_index(root).unwrap_or_else(|_| build_vault(root))
}

pub fn save_vault(root: &Path, vault: &Vault) -> Result<(), String> {
    write_index_file(&default_index_path(root), &vault.to_bytes())
}

pub fn sync_tool() -> Result<String, String> {
    let root = vault_root();
    let (path, count) = sync_tree(&root)?;
    let mut out = format!("synced {count} nodes\nwrote {}", path.display());
    for warning in long_file_warnings(&root).into_iter().take(20) {
        out.push('\n');
        out.push_str(&warning);
    }
    Ok(out)
}
