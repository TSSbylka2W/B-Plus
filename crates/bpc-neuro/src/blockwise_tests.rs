use super::BLOCKWISE_ATTEMPTS;
use super::blocks::{extract_body, split_blocks, wrap};
use super::compile::check_source;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_origin::{SourceOrigin, TaggedSource};

fn task() -> AgentTask {
    let mut task = AgentTask::new(
        crate::verify_pool_types::CodeLanguage::Rust,
        "solution.rs",
        "pub fn sum(values: &[i64]) -> i64",
    );
    task.task = Some("sum slice values".to_owned());
    task.seed = 7;
    task.iterations = 2;
    task.batch = 2;
    task
}

#[test]
fn splits_body_into_logical_blocks_and_probe_compiles() {
    let source = "pub fn sum(values: &[i64]) -> i64 {\n    let mut acc = 0;\n    for value in values {\n        acc += *value;\n    }\n    acc\n}\n";
    let body = extract_body(source).expect("body");
    let blocks = split_blocks(&body);
    assert!(blocks.len() >= 3, "{blocks:?}");
    let probe = wrap(&task(), &blocks[..1], true);
    let (ok, _) = check_source(&probe);
    assert!(ok, "{probe}");
    let full = wrap(&task(), &blocks, false);
    let (ok, diagnostics) = check_source(&full);
    assert!(ok, "{diagnostics}");
    let item = TaggedSource::new(full, SourceOrigin::Nn);
    assert_eq!(item.origin, SourceOrigin::Nn);
    assert_eq!(BLOCKWISE_ATTEMPTS, 2);
}
