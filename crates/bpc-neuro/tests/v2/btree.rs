use super::btree_core_template::REFERENCE_BTREE_CORE;
use super::btree_ops_template::REFERENCE_BTREE_OPS;
use super::btree_test_template::TEST_BTREE;
use super::support::{check_baseline, check_seed_source, random_seed};
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;

pub fn task(seed: u64) -> (AgentTask, String) {
    let fn_name = format!("btree_{seed:016x}");
    let signature = format!("pub fn {fn_name}(buf: &mut [u8], ops: &[u64]) -> u64");
    let source = format!("{REFERENCE_BTREE_CORE}{REFERENCE_BTREE_OPS}").replace("__FN__", &fn_name);
    let tests = TEST_BTREE
        .replace("__FN__", &fn_name)
        .replace("__SEED__", &format!("{seed}_u64"));
    let task = AgentTask::new(CodeLanguage::Rust, "src/v2_btree.rs", &signature)
        .with_test(&tests)
        .with_quality(QualityPolicy::no_alloc());
    (task, source)
}

pub fn verify_oracles(seed: u64) {
    let (task, source) = task(seed);
    assert!(
        check_seed_source(&task, &source, "v2-btree-reference"),
        "reference fixed-buffer btree oracle rejected"
    );
    let broken = source.replace("if key >= lo && key <= hi {", "if key >= lo {");
    assert!(
        !check_seed_source(&task, &broken, "v2-btree-broken"),
        "broken fixed-buffer btree must fail oracle"
    );
}

pub fn run() {
    let seed = random_seed();
    verify_oracles(seed);
    let (task, _) = task(seed);
    check_baseline(&task, "v2-btree-baseline", seed);
}
