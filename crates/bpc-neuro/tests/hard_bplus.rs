mod bench_brain;
mod bplus;

use bpc_neuro::neuro_agent::AgentTask;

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

fn measure(name: &str, build: TaskBuilder, base: u64, samples: usize) -> (f64, f64, usize, usize, usize) {
    let mut successes = 0_usize;
    let mut nn_solved = 0_usize;
    let mut ir_solved = 0_usize;
    let mut cegis_solved = 0_usize;
    for sample in 0..samples {
        let seed = sample_seed(base, sample);
        let (task, _) = build(seed);
        let label = format!("hb-{name}-metric");
        let origin = bplus::support::check_baseline(&task, &label, seed);
        if !origin.is_empty() {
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
    }
    let pass1 = bplus::support::pass_at_k(samples, successes, 1);
    let pass8 = bplus::support::pass_at_k(samples, successes, 8);
    eprintln!(
        "BENCH_BPLUS {name} pass@1={pass1:.3} pass@8={pass8:.3} successes={successes}/{samples} nn_solved={nn_solved} ir_solved={ir_solved} cegis={cegis_solved}"
    );
    (pass1, pass8, nn_solved, ir_solved, cegis_solved)
}

#[test]
fn hard_bplus_suite_metrics() {
    let base = bplus::support::random_seed();
    let samples = bench_seeds();
    bplus::frame::verify_oracles(base);
    bplus::swar::verify_oracles(base);
    bplus::ring::verify_oracles(base);
    bplus::fsm::verify_oracles(base);
    bplus::limits::verify_oracles(base);
    bplus::modinv::verify_oracles(base);
    let tasks: [(&str, TaskBuilder); 6] = [
        ("frame", bplus::frame::task),
        ("swar", bplus::swar::task),
        ("ring", bplus::ring::task),
        ("fsm", bplus::fsm::task),
        ("limits", bplus::limits::task),
        ("modinv", bplus::modinv::task),
    ];
    let mut pass1_sum = 0.0_f64;
    let mut pass8_sum = 0.0_f64;
    let mut nn_total = 0_usize;
    let mut ir_total = 0_usize;
    let mut cegis_total = 0_usize;
    for (name, build) in tasks {
        let (pass1, pass8, nn, ir, cegis) = measure(name, build, base, samples);
        pass1_sum += pass1;
        pass8_sum += pass8;
        nn_total = nn_total.saturating_add(nn);
        ir_total = ir_total.saturating_add(ir);
        cegis_total = cegis_total.saturating_add(cegis);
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
