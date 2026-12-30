use super::ring_templates::REFERENCE_RING;
use super::ring_test_template::TEST_RING;
use super::support::{check_baseline, check_seed_source, random_seed};
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;

pub fn task(seed: u64) -> (AgentTask, String) {
    let fn_name = format!("ring_{seed:016x}");
    let struct_name = format!("RingBuf_{seed:016x}");
    let signature = format!("pub fn {fn_name}(capacity: u32, ops: &[u64]) -> u64");
    let source = REFERENCE_RING
        .replace("__FN__", &fn_name)
        .replace("__RING__", &struct_name);
    let tests = TEST_RING
        .replace("__FN__", &fn_name)
        .replace("__RING__", &struct_name)
        .replace("__SEED__", &format!("{seed}_u64"));
    let task = AgentTask::new(CodeLanguage::Rust, "src/v2_ring.rs", &signature)
        .with_test(&tests)
        .with_quality(QualityPolicy::no_alloc());
    (task, source)
}

pub fn verify_oracles(seed: u64) {
    let (task, source) = task(seed);
    assert!(
        check_seed_source(&task, &source, "v2-ring-reference"),
        "reference lock-free ring oracle rejected"
    );
    let broken = source.replace("if tail.wrapping_sub(head) >= limit {", "if false {");
    assert!(
        !check_seed_source(&task, &broken, "v2-ring-broken"),
        "broken lock-free ring must fail oracle"
    );
}

pub fn run() {
    let seed = random_seed();
    verify_oracles(seed);
    let (task, _) = task(seed);
    check_baseline(&task, "v2-ring-baseline", seed);
}
