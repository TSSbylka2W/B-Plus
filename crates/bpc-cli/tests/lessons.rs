use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(|crates| crates.parent())
        .map_or_else(|| manifest.clone(), std::path::Path::to_path_buf)
}

#[test]
fn lessons_are_rejected_with_expected_codes() {
    let root = repo_root();
    let lessons = root.join("tests").join("lessons");
    let manifest_path = lessons.join("cases.txt");
    let manifest = fs::read_to_string(&manifest_path);
    let Ok(manifest) = manifest else {
        panic!("cannot read {}", manifest_path.display());
    };
    let mut checked = 0_usize;
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('|').collect();
        assert_eq!(parts.len(), 3, "bad lesson entry: {trimmed}");
        let name = parts[0];
        let code = parts[1];
        let path = lessons.join(format!("{name}.bplus"));
        let output = Command::new(env!("CARGO_BIN_EXE_bpc"))
            .arg("check")
            .arg(&path)
            .current_dir(&root)
            .output();
        let Ok(output) = output else {
            panic!("cannot run bpc for {name}");
        };
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success(),
            "lesson {name} was accepted, expected {code}; stderr: {stderr}"
        );
        let marker = format!("error[{code}]");
        assert!(
            stderr.contains(&marker),
            "lesson {name} did not report {code}; stderr: {stderr}"
        );
        checked += 1;
    }
    assert!(
        checked >= 10,
        "expected at least 10 lessons, checked {checked}"
    );
}
