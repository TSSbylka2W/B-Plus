use bpc_neuro::neuro_agent::AgentTask;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn random_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0x9e37_79b9_7f4a_7c15_u64, |duration| {
            u64::try_from(duration.as_nanos() & u128::from(u64::MAX))
                .unwrap_or(0x9e37_79b9_7f4a_7c15_u64)
        })
}

pub fn benchmark_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("bpc-hb-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(root.join(".bpc"));
    root
}

pub fn check_seed_source(task: &AgentTask, source: &str, label: &str) -> bool {
    let root = benchmark_root(label);
    let agent_task = AgentTask {
        batch: 1,
        iterations: 1,
        write_target: false,
        seed_source: Some(source.to_owned()),
        ..task.clone()
    };
    let outcome = crate::bench_brain::run_benchmark_task(&root, &agent_task);
    let _ = fs::remove_dir_all(&root);
    match outcome {
        Ok(outcome) if outcome.success => true,
        Ok(outcome) => {
            eprintln!("{label} rejected: {}", outcome.diagnostics);
            false
        }
        Err(error) => {
            eprintln!("{label} agent error: {error}");
            false
        }
    }
}

fn ratio(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

pub fn pass_at_k(n: usize, c: usize, k: usize) -> f64 {
    if n == 0 || k == 0 {
        return 0.0;
    }
    if k >= n {
        return if c == 0 { 0.0 } else { 1.0 };
    }
    if n.saturating_sub(c) < k {
        return 1.0;
    }
    let mut product = 1.0_f64;
    for index in 0..k {
        product *= ratio(n.saturating_sub(c + index)) / ratio(n - index);
    }
    1.0 - product
}

pub const BENCH_BATCH: usize = 128;
pub const BENCH_ITERATIONS: usize = 8;

pub fn check_baseline(task: &AgentTask, label: &str, seed: u64) -> String {
    let root = benchmark_root(label);
    let agent_task = AgentTask {
        batch: BENCH_BATCH,
        iterations: BENCH_ITERATIONS,
        write_target: false,
        seed,
        ..task.clone()
    };
    let outcome = crate::bench_brain::run_benchmark_task(&root, &agent_task);
    let _ = fs::remove_dir_all(&root);
    match outcome {
        Ok(outcome) if outcome.success => {
            let recheck =
                check_seed_source(&agent_task, &outcome.code, &format!("{label}-recheck"));
            assert!(recheck, "{label} false success");
            eprintln!(
                "{label} SOLVED seed={seed} origin={} ({})",
                outcome.solved_by,
                outcome.code.lines().count()
            );
            outcome.solved_by
        }
        Ok(outcome) => {
            if std::env::var("BPC_BENCH_TRACE").is_ok() {
                eprintln!(
                    "{label} iterations={} gpu_ms={} verify_ms={} elapsed_ms={} {}",
                    outcome.iterations,
                    outcome.gpu_ms,
                    outcome.verify_ms,
                    outcome.elapsed_ms,
                    bpc_neuro::gpu_resident::resident_report()
                );
                for line in outcome.trace.iter().take(40) {
                    eprintln!("{label} trace: {line}");
                }
            }
            eprintln!(
                "{label} unsolved seed={seed} diagnostics={}",
                outcome.diagnostics.chars().take(140).collect::<String>()
            );
            String::new()
        }
        Err(error) => {
            eprintln!("{label} agent error seed={seed}: {error}");
            String::new()
        }
    }
}
