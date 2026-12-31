mod v2;

use bpc_neuro::neuro_agent::AgentTask;

#[test]
fn procedural_tlv_zero_alloc_fuzz() {
    v2::tlv::run();
}

#[test]
fn procedural_swar_bitplane_fuzz() {
    v2::bitplane::run();
}

#[test]
fn procedural_fixed_buffer_btree_fuzz() {
    v2::btree::run();
}

#[test]
fn procedural_tiled_conv5d_fuzz() {
    v2::conv::run();
}

#[test]
fn procedural_csr_graph_fuzz() {
    v2::graph::run();
}

#[test]
fn procedural_lockfree_ring_fuzz() {
    v2::ring::run();
}

type TaskBuilder = fn(u64) -> (AgentTask, String);

fn sample_seed(base: u64, sample: usize) -> u64 {
    let index = u64::try_from(sample).unwrap_or(0);
    base.wrapping_add(index.wrapping_mul(0x9e37_79b9_7f4a_7c15))
}

fn bench_seeds() -> usize {
    std::env::var("BPC_BENCH_SEEDS")
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(2)
        .clamp(1, 8)
}

fn measure(name: &str, build: TaskBuilder, base: u64, samples: usize) -> (f64, f64) {
    let mut successes = 0_usize;
    for sample in 0..samples {
        let seed = sample_seed(base, sample);
        let (task, _) = build(seed);
        let label = format!("v2-{name}-metric");
        if v2::support::check_baseline(&task, &label, seed) {
            successes = successes.saturating_add(1);
        }
    }
    let pass1 = v2::support::pass_at_k(samples, successes, 1);
    let pass8 = v2::support::pass_at_k(samples, successes, 8);
    eprintln!(
        "BENCH_V2 {name} pass@1={pass1:.3} pass@8={pass8:.3} successes={successes}/{samples}"
    );
    (pass1, pass8)
}

#[test]
fn hard_v2_suite_metrics() {
    let base = v2::support::random_seed();
    let samples = bench_seeds();
    v2::tlv::verify_oracles(base);
    v2::bitplane::verify_oracles(base);
    v2::btree::verify_oracles(base);
    v2::conv::verify_oracles(base);
    v2::graph::verify_oracles(base);
    v2::ring::verify_oracles(base);
    let tasks: [(&str, TaskBuilder); 6] = [
        ("tlv", v2::tlv::task),
        ("bits", v2::bitplane::task),
        ("btree", v2::btree::task),
        ("conv", v2::conv::task),
        ("graph", v2::graph::task),
        ("ring", v2::ring::task),
    ];
    let mut pass1_sum = 0.0_f64;
    let mut pass8_sum = 0.0_f64;
    for (name, build) in tasks {
        let (pass1, pass8) = measure(name, build, base, samples);
        pass1_sum += pass1;
        pass8_sum += pass8;
    }
    let total = f64::from(u32::try_from(tasks.len()).unwrap_or(u32::MAX));
    eprintln!(
        "BENCH_V2 TOTAL pass@1={:.3} pass@8={:.3}",
        pass1_sum / total,
        pass8_sum / total
    );
}
