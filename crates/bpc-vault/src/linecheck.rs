use crate::manifest::collect_files;
use std::fs;
use std::path::Path;

pub const MAX_FILE_LINES: usize = 300;
pub const WARN_FILE_LINES: usize = 290;

pub fn line_warning(relative: &str, lines: usize) -> Option<String> {
    if lines < WARN_FILE_LINES {
        return None;
    }
    Some(format!("WARN: {relative} {lines}/{MAX_FILE_LINES} lines"))
}

pub fn comment_lines(source: &str) -> usize {
    source
        .lines()
        .filter(|line| {
            let trimmed = line.trim_start();
            trimmed.starts_with("//") || trimmed.starts_with("/*")
        })
        .count()
}

pub fn comment_warning(relative: &str, comments: usize) -> Option<String> {
    if comments == 0 {
        return None;
    }
    Some(format!(
        "WARN: {relative} {comments} comment line(s) (must be 0)"
    ))
}

pub fn long_file_warnings(root: &Path) -> Vec<String> {
    let files = collect_files(root);
    let mut out = Vec::new();
    for rel in files.keys() {
        let ext = Path::new(rel).extension().and_then(|value| value.to_str());
        if !matches!(ext, Some("rs" | "bplus")) {
            continue;
        }
        let Ok(text) = fs::read_to_string(root.join(rel)) else {
            continue;
        };
        if let Some(warning) = line_warning(rel, text.lines().count()) {
            out.push(warning);
        }
        if let Some(warning) = comment_warning(rel, comment_lines(&text)) {
            out.push(warning);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{line_warning, long_file_warnings};
    use std::fs;

    #[test]
    fn warns_at_ninety_percent_and_above() {
        assert_eq!(line_warning("src/a.rs", 289), None);
        assert_eq!(
            line_warning("src/a.rs", 290),
            Some("WARN: src/a.rs 290/300 lines".to_owned())
        );
        assert_eq!(
            line_warning("src/a.rs", 303),
            Some("WARN: src/a.rs 303/300 lines".to_owned())
        );
    }

    #[test]
    fn scans_workspace_code_files() {
        let root = std::env::temp_dir().join(format!("bpc-linecheck-test-{}", std::process::id()));
        let src = root.join("crates").join("demo").join("src");
        let _ = fs::create_dir_all(&src);
        let big = "fn line() {}\n".repeat(303);
        let _ = fs::write(src.join("big.rs"), big);
        let _ = fs::write(src.join("small.rs"), "fn ok() {}\n");
        let warnings = long_file_warnings(&root);
        assert!(
            warnings
                .iter()
                .any(|item| item == "WARN: crates/demo/src/big.rs 303/300 lines"),
            "{warnings:?}"
        );
        assert!(!warnings.iter().any(|item| item.contains("small.rs")));
        let _ = fs::remove_dir_all(&root);
    }
}
