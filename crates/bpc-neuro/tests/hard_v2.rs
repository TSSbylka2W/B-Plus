mod bench_brain;
mod bench_pool;
mod v2;

use bpc_neuro::neuro_agent::AgentTask;
use rayon::prelude::*;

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

fn run_sample(name: &str, build: TaskBuilder, base: u64, sample: usize) -> String {
    let seed = sample_seed(base, sample);
    let (task, _) = build(seed);
    let label = format!("v2-{name}-metric-{sample}");
    v2::support::check_baseline(&task, &label, seed)
}

#[test]
fn hard_v2_oracles_sanity() {
    let base = v2::support::random_seed();
    v2::tlv::verify_oracles(base);
    v2::bitplane::verify_oracles(base);
    v2::btree::verify_oracles(base);
    v2::conv::verify_oracles(base);
    v2::graph::verify_oracles(base);
    v2::ring::verify_oracles(base);
}

#[test]
fn hard_v2_suite_metrics() {
    let base = v2::support::random_seed();
    let samples = bench_seeds();
    let tasks: [(&str, TaskBuilder); 6] = [
        ("tlv", v2::tlv::task),
        ("bits", v2::bitplane::task),
        ("btree", v2::btree::task),
        ("conv", v2::conv::task),
        ("graph", v2::graph::task),
        ("ring", v2::ring::task),
    ];
    let work = || {
        (0..tasks.len())
            .into_par_iter()
            .flat_map_iter(|index| {
                let (name, build) = tasks[index];
                (0..samples).map(move |sample| (index, run_sample(name, build, base, sample)))
            })
            .collect::<Vec<(usize, String)>>()
    };
    let results = bench_pool::pool().map_or_else(work, |pool| pool.install(work));
    let mut pass1_sum = 0.0_f64;
    let mut pass8_sum = 0.0_f64;
    let mut nn_total = 0_usize;
    let mut ir_total = 0_usize;
    let mut cegis_total = 0_usize;
    for (index, (name, _)) in tasks.iter().enumerate() {
        let mut successes = 0_usize;
        let mut nn_solved = 0_usize;
        let mut ir_solved = 0_usize;
        let mut cegis_solved = 0_usize;
        for (_, origin) in results.iter().filter(|(task, _)| *task == index) {
            if origin.is_empty() {
                continue;
            }
            successes = successes.saturating_add(1);
            match origin.as_str() {
                "nn" => nn_solved = nn_solved.saturating_add(1),
                "cegis" => {
                    nn_solved = nn_solved.saturating_add(1);
                    cegis_solved = cegis_solved.saturating_add(1);
                }
                _ => ir_solved = ir_solved.saturating_add(1),
            }
        }
        let pass1 = v2::support::pass_at_k(samples, successes, 1);
        let pass8 = v2::support::pass_at_k(samples, successes, 8);
        eprintln!(
            "BENCH_V2 {name} pass@1={pass1:.3} pass@8={pass8:.3} successes={successes}/{samples} nn_solved={nn_solved} ir_solved={ir_solved} cegis={cegis_solved}"
        );
        pass1_sum += pass1;
        pass8_sum += pass8;
        nn_total = nn_total.saturating_add(nn_solved);
        ir_total = ir_total.saturating_add(ir_solved);
        cegis_total = cegis_total.saturating_add(cegis_solved);
    }
    let total = f64::from(u32::try_from(tasks.len()).unwrap_or(u32::MAX));
    eprintln!(
        "BENCH_V2 TOTAL pass@1={:.3} pass@8={:.3} nn_solved={} ir_solved={} cegis={}",
        pass1_sum / total,
        pass8_sum / total,
        nn_total,
        ir_total,
        cegis_total
    );
}
