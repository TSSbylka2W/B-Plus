use super::support::{check_baseline, check_seed_source, random_seed};
use super::tlv_templates::{REFERENCE_TLV, TEST_TLV};
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;

pub fn task(seed: u64) -> (AgentTask, String) {
    let fn_name = format!("tlv_digest_{seed:016x}");
    let signature = format!("pub fn {fn_name}(data: &[u8]) -> Option<u64>");
    let source = REFERENCE_TLV.replace("__FN__", &fn_name);
    let tests = TEST_TLV
        .replace("__FN__", &fn_name)
        .replace("__SEED__", &format!("{seed}_u64"));
    let task = AgentTask::new(CodeLanguage::Rust, "src/v2_tlv.rs", &signature)
        .with_test(&tests)
        .with_quality(QualityPolicy::no_alloc());
    (task, source)
}

pub fn verify_oracles(seed: u64) {
    let (task, source) = task(seed);
    assert!(
        check_seed_source(&task, &source, "v2-tlv-reference"),
        "reference TLV oracle rejected"
    );
    let broken = source.replace("Some(hash)", "Some(hash ^ 1)");
    assert!(
        !check_seed_source(&task, &broken, "v2-tlv-broken"),
        "broken TLV digest must fail oracle"
    );
}

pub fn run() {
    let seed = random_seed();
    verify_oracles(seed);
    let (task, _) = task(seed);
    check_baseline(&task, "v2-tlv-baseline", seed);
}
