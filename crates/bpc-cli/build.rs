use std::path::{Path, PathBuf};

fn main() {
    let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") else {
        return;
    };
    let Some(root) = PathBuf::from(manifest)
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
    else {
        return;
    };
    for relative in ["crates", "std", "AGENTS", "CODE_RULES.md", "AGENTS.md"] {
        println!("cargo:rerun-if-changed={}", root.join(relative).display());
    }
    if let Err(error) = bpc_vault::sync_if_stale(&root) {
        println!("cargo:warning=bpc vault sync failed: {error}");
    }
}
