use super::{PromotionEvidence, promote_and_rebuild_with};
use std::cell::Cell;
use std::fs;

fn temp_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("bpc-evolve-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(&root);
    root
}

#[test]
fn rejected_promotion_skips_rebuild_and_keeps_original() {
    let root = temp_root("reject");
    let sandbox = temp_root("reject-sandbox");
    let original = "pub fn value() -> i64 { 1 }\n";
    let changed = "pub fn value() -> i64 { 2 }\n";
    let _ = fs::create_dir_all(root.join("src"));
    let _ = fs::create_dir_all(sandbox.join("src"));
    let _ = fs::write(root.join("src/lib.rs"), original);
    let _ = fs::write(sandbox.join("src/lib.rs"), changed);
    let calls = Cell::new(0_u32);
    let result = promote_and_rebuild_with(
        &root,
        &sandbox,
        "src/lib.rs",
        PromotionEvidence {
            workspace_tests_passed: true,
            clippy_warnings: 0,
            benchmark_before: 10,
            benchmark_after: 10,
        },
        |_| {
            calls.set(calls.get() + 1);
            Ok(())
        },
    );
    assert_eq!(result, Ok(false));
    assert_eq!(calls.get(), 0);
    assert_eq!(
        fs::read_to_string(root.join("src/lib.rs")).unwrap_or_default(),
        original
    );
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&sandbox);
}

#[test]
fn proven_metric_growth_promotes_then_rebuilds() {
    let root = temp_root("accept");
    let sandbox = temp_root("accept-sandbox");
    let original = "pub fn value() -> i64 { 1 }\n";
    let changed = "pub fn value() -> i64 { 2 }\n";
    let _ = fs::create_dir_all(root.join("src"));
    let _ = fs::create_dir_all(sandbox.join("src"));
    let _ = fs::write(root.join("src/lib.rs"), original);
    let _ = fs::write(sandbox.join("src/lib.rs"), changed);
    let calls = Cell::new(0_u32);
    let result = promote_and_rebuild_with(
        &root,
        &sandbox,
        "src/lib.rs",
        PromotionEvidence {
            workspace_tests_passed: true,
            clippy_warnings: 0,
            benchmark_before: 10,
            benchmark_after: 12,
        },
        |_| {
            calls.set(calls.get() + 1);
            Ok(())
        },
    );
    assert_eq!(result, Ok(true));
    assert_eq!(calls.get(), 1);
    assert_eq!(
        fs::read_to_string(root.join("src/lib.rs")).unwrap_or_default(),
        changed
    );
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&sandbox);
}
