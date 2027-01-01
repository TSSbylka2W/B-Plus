mod bench_brain;
mod v4;

use std::fmt::Write as _;

type CaseRunner = fn(u64) -> (bool, String);

fn sample_seed(base: u64, sample: usize) -> u64 {
    let index = u64::try_from(sample).unwrap_or(0);
    base.wrapping_add(index.wrapping_mul(0x9e37_79b9_7f4a_7c15))
}

fn as_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

fn base_seed() -> u64 {
    std::env::var("BPC_V4_SEED")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or_else(v4::vm::seed)
}

fn print_case(name: &str, successes: usize, samples: usize, nn: usize, ir: usize, cegis: usize) {
    let pass1 = v4::support::pass_at_k(samples, successes, 1);
    let pass8 = v4::support::pass_at_k(samples, successes, 8);
    eprintln!(
        "BENCH_V4 {name} pass@1={pass1:.3} pass@8={pass8:.3} successes={successes}/{samples} nn_solved={nn} ir_solved={ir} cegis={cegis}"
    );
}

#[test]
fn hard_v4_oracles() {
    let base = base_seed();
    let seed = sample_seed(base, 0);
    v4::vm::verify_oracles(seed);
    v4::stack::verify_oracles(seed);
    v4::stream::verify_oracles(seed);
}

#[test]
fn hard_v4_suite_metrics() {
    let base = base_seed();
    let samples = v4::support::bench_seeds();
    let cases: [(&str, CaseRunner); 3] = [
        ("randomized_mealy_vm", v4::vm::run),
        ("tagged_atomic_stack", v4::stack::run),
        ("resilient_framed_stream", v4::stream::run),
    ];
    let mut pass1_sum = 0.0_f64;
    let mut pass8_sum = 0.0_f64;
    let mut nn_total = 0_usize;
    let mut ir_total = 0_usize;
    let mut cegis_total = 0_usize;
    for (name, runner) in cases {
        let mut successes = 0_usize;
        let mut nn_solved = 0_usize;
        let mut ir_solved = 0_usize;
        let mut cegis_solved = 0_usize;
        for sample in 0..samples {
            let seed = sample_seed(base, sample);
            let (solved, origin) = runner(seed);
            if solved {
                successes += 1;
                match origin.as_str() {
                    "nn" => nn_solved += 1,
                    "cegis" => {
                        nn_solved += 1;
                        cegis_solved += 1;
                    }
                    _ => ir_solved += 1,
                }
            }
        }
        let pass1 = v4::support::pass_at_k(samples, successes, 1);
        let pass8 = v4::support::pass_at_k(samples, successes, 8);
        print_case(name, successes, samples, nn_solved, ir_solved, cegis_solved);
        pass1_sum += pass1;
        pass8_sum += pass8;
        nn_total = nn_total.saturating_add(nn_solved);
        ir_total = ir_total.saturating_add(ir_solved);
        cegis_total = cegis_total.saturating_add(cegis_solved);
    }
    let total = f64::from(u32::try_from(cases.len()).unwrap_or(u32::MAX));
    let mut summary = String::new();
    let _ = writeln!(
        summary,
        "BENCH_V4 TOTAL pass@1={:.3} pass@8={:.3} nn_solved={} ir_solved={} cegis={}",
        pass1_sum / total,
        pass8_sum / total,
        nn_total,
        ir_total,
        cegis_total
    );
    eprint!("{summary}");
}

#[test]
fn hard_v4_repo_integration() {
    let (solved, origin) = v4::repo::run();
    let successes = usize::from(solved);
    let nn_solved = usize::from(solved && origin != "ir");
    let ir_solved = usize::from(solved && origin == "ir");
    let cegis_solved = usize::from(solved && origin == "cegis");
    print_case(
        "repo_six_module_integration",
        successes,
        1,
        nn_solved,
        ir_solved,
        cegis_solved,
    );
    let _ = as_f64(successes);
}
