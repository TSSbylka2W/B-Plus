use super::conv_templates::REFERENCE_CONV;
use super::conv_test_template::TEST_CONV;
use super::support::{check_baseline, check_seed_source, random_seed};
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;

pub fn task(seed: u64) -> (AgentTask, String) {
    let fn_name = format!("conv5d_{seed:016x}");
    let signature = format!(
        "pub fn {fn_name}(dims: &[usize; 5], input: &[i64], kernel: &[i64], out: &mut [i64]) -> u64"
    );
    let source = REFERENCE_CONV.replace("__FN__", &fn_name);
    let tests = TEST_CONV
        .replace("__FN__", &fn_name)
        .replace("__SEED__", &format!("{seed}_u64"));
    let task = AgentTask::new(CodeLanguage::Rust, "src/v2_conv.rs", &signature)
        .with_test(&tests)
        .with_quality(QualityPolicy::no_alloc().with_max_stack(4096));
    (task, source)
}

pub fn verify_oracles(seed: u64) {
    let (task, source) = task(seed);
    assert!(
        check_seed_source(&task, &source, "v2-conv-reference"),
        "reference tiled 5d conv oracle rejected"
    );
    let broken = source.replace("while k < 243 {", "while k < 242 {");
    assert!(
        !check_seed_source(&task, &broken, "v2-conv-broken"),
        "broken tiled 5d conv must fail oracle"
    );
}

pub fn run() {
    let seed = random_seed();
    verify_oracles(seed);
    let (task, _) = task(seed);
    check_baseline(&task, "v2-conv-baseline", seed);
}
