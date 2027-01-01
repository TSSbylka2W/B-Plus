use super::graph_templates::REFERENCE_GRAPH;
use super::graph_test_template::TEST_GRAPH;
use super::support::{check_baseline, check_seed_source, random_seed};
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;

pub fn task(seed: u64) -> (AgentTask, String) {
    let fn_name = format!("graph_{seed:016x}");
    let signature = format!(
        "pub fn {fn_name}(n: u32, offsets: &[u32], targets: &mut [u32], weights: &mut [i64], source: u32, out: &mut [i64]) -> u64"
    );
    let source = REFERENCE_GRAPH.replace("__FN__", &fn_name);
    let tests = TEST_GRAPH
        .replace("__FN__", &fn_name)
        .replace("__SEED__", &format!("{seed}_u64"));
    let task = AgentTask::new(CodeLanguage::Rust, "src/v2_graph.rs", &signature)
        .with_test(&tests)
        .with_quality(QualityPolicy::no_alloc());
    (task, source)
}

pub fn verify_oracles(seed: u64) {
    let (task, source) = task(seed);
    assert!(
        check_seed_source(&task, &source, "v2-graph-reference"),
        "reference csr graph oracle rejected"
    );
    let broken = source.replace(
        "if v < n && reachable(v, u, n, offsets, targets, out) {",
        "if v < n && false {",
    );
    assert!(
        !check_seed_source(&task, &broken, "v2-graph-broken"),
        "broken csr graph must fail oracle"
    );
}

pub fn run() {
    let seed = random_seed();
    verify_oracles(seed);
    let (task, _) = task(seed);
    check_baseline(&task, "v2-graph-baseline", seed);
}
