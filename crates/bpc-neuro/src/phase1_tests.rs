use super::{Phase1Config, load_weights, train_phase1_with_extra};
use std::fs;

#[test]
fn phase1_trains_on_rust_and_bplus_corpus() {
    let root = std::env::temp_dir().join(format!("bpc-phase1-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(root.join("crates/demo/src"));
    let _ = fs::create_dir_all(root.join("std"));
    let rust = "pub fn add(left: i64, right: i64) -> i64 {\n    left + right\n}\n\
pub fn mul(left: i64, right: i64) -> i64 {\n    left * right\n}\n";
    let bplus = "fn sum(values: i64) -> i64 {\n    return values + 1\n}\n";
    let _ = fs::write(root.join("crates/demo/src/lib.rs"), rust);
    let _ = fs::write(root.join("std/math.bplus"), bplus);
    let config = Phase1Config {
        neurons: 16,
        context_tokens: 4,
        ticks: 3,
        max_docs: 8,
        max_samples: 8,
        eval_batch: 1,
    };
    let report = train_phase1_with_extra(&root, &config, &[]).expect("phase1");
    assert_eq!(report.docs, 2);
    assert!(report.rust_docs >= 1);
    assert!(report.bplus_docs >= 1);
    assert!(report.samples > 0);
    assert!(report.tokens > 0);
    assert!(report.total_spikes > 0);
    assert!(report.updates > 0);
    assert!(std::path::Path::new(&report.saved_weights).is_file());
    let (neurons, weights) = load_weights(&root).expect("weights");
    assert_eq!(neurons, 16);
    assert_eq!(weights.len(), 256);
    let _ = fs::remove_dir_all(&root);
}
