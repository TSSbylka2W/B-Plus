mod bench_brain;
mod bench_pool;
mod bplus;

use bpc_neuro::neuro_agent::AgentTask;
use rayon::prelude::*;

#[test]
fn bplus_packed_frame_property() {
    bplus::frame::run();
}

#[test]
fn bplus_swar_dispatch_property() {
    bplus::swar::run();
}

#[test]
fn bplus_ring_state_property() {
    bplus::ring::run();
}

#[test]
fn bplus_fsm_dispatch_property() {
    bplus::fsm::run();
}

#[test]
fn bplus_bounded_limits_property() {
    bplus::limits::run();
}

#[test]
fn bplus_modular_solver_property() {
    bplus::modinv::run();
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
    let label = format!("hb-{name}-metric-{sample}");
    bplus::support::check_baseline(&task, &label, seed)
}

#[test]
fn hard_bplus_oracles_sanity() {
    let base = bplus::support::random_seed();
    bplus::frame::verify_oracles(base);
    bplus::swar::verify_oracles(base);
    bplus::ring::verify_oracles(base);
    bplus::fsm::verify_oracles(base);
    bplus::limits::verify_oracles(base);
    bplus::modinv::verify_oracles(base);
}

#[test]
fn hard_bplus_suite_metrics() {
    let base = bplus::support::random_seed();
    let samples = bench_seeds();
    let tasks: [(&str, TaskBuilder); 6] = [
        ("frame", bplus::frame::task),
        ("swar", bplus::swar::task),
        ("ring", bplus::ring::task),
        ("fsm", bplus::fsm::task),
        ("limits", bplus::limits::task),
        ("modinv", bplus::modinv::task),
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
        let pass1 = bplus::support::pass_at_k(samples, successes, 1);
        let pass8 = bplus::support::pass_at_k(samples, successes, 8);
        eprintln!(
            "BENCH_BPLUS {name} pass@1={pass1:.3} pass@8={pass8:.3} successes={successes}/{samples} nn_solved={nn_solved} ir_solved={ir_solved} cegis={cegis_solved}"
        );
        pass1_sum += pass1;
        pass8_sum += pass8;
        nn_total = nn_total.saturating_add(nn_solved);
        ir_total = ir_total.saturating_add(ir_solved);
        cegis_total = cegis_total.saturating_add(cegis_solved);
    }
    let total = f64::from(u32::try_from(tasks.len()).unwrap_or(u32::MAX));
    eprintln!(
        "BENCH_BPLUS TOTAL pass@1={:.3} pass@8={:.3} nn_solved={} ir_solved={} cegis={}",
        pass1_sum / total,
        pass8_sum / total,
        nn_total,
        ir_total,
        cegis_total
    );
}
