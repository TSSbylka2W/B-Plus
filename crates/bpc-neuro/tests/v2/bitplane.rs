use super::bitplane_templates::{REFERENCE_BITPLANE, TEST_BITPLANE};
use super::support::{check_baseline, check_seed_source};
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;

pub fn task(seed: u64) -> (AgentTask, String) {
    let fn_name = format!("bits_{seed:016x}");
    let signature = format!("pub fn {fn_name}(words: &[u64; 4], op: u32, arg: u32) -> u32");
    let source = REFERENCE_BITPLANE.replace("__FN__", &fn_name);
    let tests = TEST_BITPLANE
        .replace("__FN__", &fn_name)
        .replace("__SEED__", &format!("{seed}_u64"));
    let task = AgentTask::new(CodeLanguage::Rust, "src/v2_bits.rs", &signature)
        .with_test(&tests)
        .with_quality(QualityPolicy::no_alloc());
    (task, source)
}

pub fn verify_oracles(seed: u64) {
    let (task, source) = task(seed);
    assert!(
        check_seed_source(&task, &source, "v2-bits-reference"),
        "reference bitplane oracle rejected"
    );
    let broken = source.replace("if remaining < ones {", "if remaining <= ones + 1000 {");
    assert!(
        !check_seed_source(&task, &broken, "v2-bits-broken"),
        "broken bitplane must fail oracle"
    );
}

pub fn run() {
    let seed = super::support::random_seed();
    verify_oracles(seed);
    let (task, _) = task(seed);
    check_baseline(&task, "v2-bits-baseline", seed);
}
