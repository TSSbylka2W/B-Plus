use std::fs;
use std::path::{Path, PathBuf};

const ENV_OVERRIDE: &str = "BPC_NEURO_TMP";
const RAM_ROOT: &str = "R:\\tmp";

fn writable_dir(path: PathBuf) -> Option<PathBuf> {
    fs::create_dir_all(&path).ok()?;
    Some(path)
}

fn tagged(base: &Path) -> PathBuf {
    base.join(format!("bpc-sandbox-{}", std::process::id()))
}

pub fn sandbox_root() -> PathBuf {
    if let Ok(path) = std::env::var(ENV_OVERRIDE) {
        let trimmed = path.trim();
        if !trimmed.is_empty()
            && let Some(dir) = writable_dir(tagged(Path::new(trimmed)))
        {
            return dir;
        }
    }
    if let Some(dir) = writable_dir(tagged(Path::new(RAM_ROOT))) {
        return dir;
    }
    writable_dir(tagged(&std::env::temp_dir())).unwrap_or_else(std::env::temp_dir)
}

pub fn sandbox_subdir(name: &str) -> Option<PathBuf> {
    writable_dir(sandbox_root().join(name))
}

pub fn cargo_target_dir() -> Option<PathBuf> {
    sandbox_subdir("cargo_cache")
}

#[cfg(test)]
mod tests {
    #[test]
    fn sandbox_subdir_creates_directory() {
        let name = format!("bpc-sandbox-test-{}", std::process::id());
        let Some(dir) = super::sandbox_subdir(&name) else {
            return;
        };
        assert!(dir.is_dir());
        let _ = std::fs::remove_dir_all(dir);
    }
}
