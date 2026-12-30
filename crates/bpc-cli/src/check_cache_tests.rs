use crate::check_cache::{FingerprintSnapshot, check_source_with_root};
use crate::check_cache_store::{is_fresh, write};
use bpc_parser::parse_program;
use std::fs;
use std::path::{Path, PathBuf};

fn snapshot(source: &str) -> FingerprintSnapshot {
    let program = parse_program(source, "cache-test.bplus").expect("parse fixture");
    FingerprintSnapshot::build(&program, "cache-test.bplus")
}

fn digest_for(snapshot: &FingerprintSnapshot, function: &str) -> String {
    let prefix = format!("{function}#");
    snapshot
        .functions
        .iter()
        .find(|entry| entry.label.starts_with(&prefix))
        .map(|entry| entry.digest.clone())
        .expect("function fingerprint")
}

fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "bpc-check-cache-test-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create temp cache root");
    root
}

fn cleanup(root: &Path) {
    let _ = fs::remove_dir_all(root);
}

#[test]
fn invalidates_on_body_signature_contract_and_global_changes() {
    let base = snapshot(
        "var counter: i64 = 0 fn helper(x: i64) -> i64 requires x >= 0 { return x + 1 } fn main() { print_i64(helper(1)) }",
    );
    let body = snapshot(
        "var counter: i64 = 0 fn helper(x: i64) -> i64 requires x >= 0 { return x + 2 } fn main() { print_i64(helper(1)) }",
    );
    assert_ne!(digest_for(&base, "helper"), digest_for(&body, "helper"));
    let signature = snapshot(
        "var counter: i64 = 0 fn helper(x: i64) -> i64 { return x + 1 } fn main() { print_i64(helper(1)) }",
    );
    assert_ne!(
        digest_for(&base, "helper"),
        digest_for(&signature, "helper")
    );
    let contract = snapshot(
        "var counter: i64 = 0 fn helper(x: i64) -> i64 requires x > 0 { return x + 1 } fn main() { print_i64(helper(1)) }",
    );
    assert_ne!(digest_for(&base, "helper"), digest_for(&contract, "helper"));
    let global = snapshot(
        "var counter: i64 = 1 fn helper(x: i64) -> i64 requires x >= 0 { return x + 1 } fn main() { print_i64(helper(1)) }",
    );
    assert_ne!(digest_for(&base, "helper"), digest_for(&global, "helper"));
}

#[test]
fn unrelated_function_keeps_fingerprint() {
    let base = snapshot(
        "fn alpha(x: i64) -> i64 { return x + 1 } fn beta(x: i64) -> i64 { return x + 2 } fn main() { print_i64(alpha(1)) }",
    );
    let changed = snapshot(
        "fn alpha(x: i64) -> i64 { return x + 1 } fn beta(x: i64) -> i64 { return x + 3 } fn main() { print_i64(alpha(1)) }",
    );
    assert_eq!(digest_for(&base, "alpha"), digest_for(&changed, "alpha"));
    assert_ne!(digest_for(&base, "beta"), digest_for(&changed, "beta"));
    assert_eq!(digest_for(&base, "main"), digest_for(&changed, "main"));
}

#[test]
fn caller_fingerprint_tracks_transitive_dependencies() {
    let base = snapshot(
        "fn leaf(x: i64) -> i64 { return x + 1 } fn middle(x: i64) -> i64 { return leaf(x) } fn top(x: i64) -> i64 { return middle(x) } fn main() { print_i64(top(1)) }",
    );
    let changed = snapshot(
        "fn leaf(x: i64) -> i64 { return x + 2 } fn middle(x: i64) -> i64 { return leaf(x) } fn top(x: i64) -> i64 { return middle(x) } fn main() { print_i64(top(1)) }",
    );
    assert_ne!(digest_for(&base, "top"), digest_for(&changed, "top"));
    assert_ne!(digest_for(&base, "middle"), digest_for(&changed, "middle"));
}

#[test]
fn store_roundtrip_rejects_changes_and_corruption() {
    let root = temp_root("store");
    let path = root.join("cache.bin");
    let current = snapshot("fn main() { print_i64(1) }");
    assert!(write(&path, &current));
    assert!(is_fresh(&path, &current));
    let changed = snapshot("fn main() { print_i64(2) }");
    assert!(!is_fresh(&path, &changed));
    let mut corrupted = fs::read_to_string(&path).expect("read cache");
    corrupted.push_str("garbage\n");
    fs::write(&path, corrupted).expect("write corrupt cache");
    assert!(!is_fresh(&path, &current));
    fs::write(&path, "").expect("write empty cache");
    assert!(!is_fresh(&path, &current));
    cleanup(&root);
}

#[test]
fn check_source_reuses_and_rewrites_cache() {
    let root = temp_root("check");
    let source =
        "fn increment(x: i64) -> i64 { return x + 1 } fn main() { print_i64(increment(1)) }";
    assert!(check_source_with_root(source, "check.bplus", Some(root.clone())).is_ok());
    let cache_dir = root.join("check");
    let cache_file = fs::read_dir(&cache_dir)
        .expect("cache directory")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .next()
        .expect("cache file");
    let program = parse_program(source, "check.bplus").expect("parse fixture");
    let current = FingerprintSnapshot::build(&program, "check.bplus");
    assert!(is_fresh(&cache_file, &current));
    fs::write(&cache_file, "not a cache\n").expect("corrupt cache");
    assert!(check_source_with_root(source, "check.bplus", Some(root.clone())).is_ok());
    assert!(is_fresh(&cache_file, &current));
    let broken = "fn main() { print_i64( }";
    assert!(check_source_with_root(broken, "check.bplus", Some(root.clone())).is_err());
    cleanup(&root);
}
