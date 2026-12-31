use std::fs;
use std::path::{Path, PathBuf};

pub const MAIN_REPO: &str = "C:\\B-Plus";
pub const MAX_FILE_LINES: usize = 300;
pub const MAX_DELETE_PERCENT: usize = 20;

fn normalized(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase()
}

pub fn is_sandbox_path(path: &Path) -> bool {
    if path
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return false;
    }
    let text = normalized(path);
    let ram_prefix = "r:/tmp/bpc-sandbox-";
    if text.starts_with(ram_prefix) && text.len() > ram_prefix.len() {
        return true;
    }
    let temp = normalized(&std::env::temp_dir());
    let prefix = format!("{}/bpc-sandbox-", temp.trim_end_matches('/'));
    text.starts_with(&prefix) && text.len() > prefix.len()
}

pub fn create_sandbox(name: &str) -> Result<PathBuf, String> {
    let tag = format!("bpc-sandbox-{name}-{}", std::process::id());
    let ram = PathBuf::from("R:\\tmp").join(&tag);
    if fs::create_dir_all(&ram).is_ok() && is_sandbox_path(&ram) {
        return Ok(ram);
    }
    let temp = std::env::temp_dir().join(&tag);
    fs::create_dir_all(&temp)
        .map_err(|error| format!("cannot create sandbox `{}`: {error}", temp.display()))?;
    if !is_sandbox_path(&temp) {
        return Err(format!("sandbox path is not isolated: {}", temp.display()));
    }
    Ok(temp)
}

fn relative_text(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    normalized(rel).trim_start_matches('/').to_owned()
}

fn protected_relative(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    let file = lower.rsplit('/').next().unwrap_or("");
    if lower == ".git" || lower.starts_with(".git/") || lower.contains("/.git/") {
        return true;
    }
    if lower == "tests"
        || lower.starts_with("tests/")
        || lower.contains("/tests/")
        || lower == "crates/bpc-neuro/tests"
        || lower.starts_with("crates/bpc-neuro/tests/")
    {
        return true;
    }
    if file.starts_with("verify_")
        && Path::new(file)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("rs"))
    {
        return true;
    }
    if file == "agents.md" {
        return true;
    }
    lower.contains(".bpc/root")
        || lower.ends_with(".bpc/vault.idx")
        || lower.ends_with("l0-root-anastasia")
}

pub fn is_write_denied(root: &Path, target: &Path) -> bool {
    if target
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return true;
    }
    let rel = relative_text(root, target);
    if protected_relative(&rel) {
        return true;
    }
    let main_rel = relative_text(Path::new(MAIN_REPO), target);
    protected_relative(&main_rel)
}

fn line_count(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.lines().count()
    }
}

pub fn validate_patch(root: &Path, target: &Path, source: &str) -> Result<(), String> {
    if is_write_denied(root, target) {
        return Err(format!("safety guard denied write: {}", target.display()));
    }
    let new_lines = line_count(source);
    if new_lines > MAX_FILE_LINES {
        return Err(format!(
            "safety guard denied write: {new_lines} lines exceeds {MAX_FILE_LINES}"
        ));
    }
    let Ok(existing) = fs::read_to_string(target) else {
        return Ok(());
    };
    let old_count = line_count(&existing);
    if old_count == 0 {
        return Ok(());
    }
    let deleted = old_count.saturating_sub(new_lines);
    if deleted.saturating_mul(100) > old_count.saturating_mul(MAX_DELETE_PERCENT) {
        return Err(format!(
            "safety guard denied write: deletes {deleted}/{old_count} lines from {}",
            target.display()
        ));
    }
    Ok(())
}

pub fn guard_write(root: &Path, target: &Path, source: &str) -> Result<(), String> {
    validate_patch(root, target, source)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create `{}`: {error}", parent.display()))?;
    }
    fs::write(target, source.as_bytes())
        .map_err(|error| format!("cannot write `{}`: {error}", target.display()))
}

pub fn guard_delete(path: &Path) -> Result<(), String> {
    if !is_sandbox_path(path) {
        return Err(format!(
            "safety guard denied delete outside sandbox: {}",
            path.display()
        ));
    }
    Ok(())
}

pub fn safe_remove_file(path: &Path) -> Result<(), String> {
    guard_delete(path)?;
    fs::remove_file(path).map_err(|error| format!("cannot remove `{}`: {error}", path.display()))
}

pub fn safe_remove_dir_all(path: &Path) -> Result<(), String> {
    guard_delete(path)?;
    fs::remove_dir_all(path).map_err(|error| format!("cannot remove `{}`: {error}", path.display()))
}

pub fn resolve_target(root: &Path, target: &str) -> PathBuf {
    let path = Path::new(target);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}
