mod bench_brain;
mod bench_pool;

use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;
use rayon::prelude::*;
use std::fs;
use std::path::PathBuf;

const PARSER_TEST: &str = "#[test]\nfn parser_stress() {\n    let payload = b\"zero-copy-frame\";\n    let mut packet = vec![0u8, payload.len() as u8];\n    packet.extend_from_slice(payload);\n    let (slice, consumed) = crate::parse_packet(&packet).unwrap();\n    assert_eq!(slice, payload);\n    assert_eq!(consumed, packet.len());\n    assert!(std::ptr::eq(slice.as_ptr(), packet[2..].as_ptr()));\n    assert!(crate::parse_packet(&packet[..1]).is_err());\n    for cut in 0..packet.len() {\n        assert!(crate::parse_packet(&packet[..cut]).is_err());\n    }\n    let mut packet2 = vec![0u8, 200u8];\n    packet2.extend(std::iter::repeat(7u8).take(200));\n    let (slice2, consumed2) = crate::parse_packet(&packet2).unwrap();\n    assert_eq!(slice2.len(), 200);\n    assert!(slice2.iter().all(|byte| *byte == 7));\n    assert_eq!(consumed2, 202);\n    let mut empty = vec![0u8, 0u8];\n    let (slice3, consumed3) = crate::parse_packet(&empty).unwrap();\n    assert!(slice3.is_empty());\n    assert_eq!(consumed3, 2);\n    empty.clear();\n}\n";

const RING_TEST: &str = "#[test]\nfn spsc_stress() {\n    use std::sync::atomic::{AtomicUsize, Ordering};\n    let ring = crate::SpscRing::new(64);\n    let total = 4000usize;\n    let sum = AtomicUsize::new(0);\n    let popped = AtomicUsize::new(0);\n    std::thread::scope(|scope| {\n        scope.spawn(|| {\n            for value in 0..total {\n                while !ring.push(value as u64) {\n                    std::hint::spin_loop();\n                }\n            }\n        });\n        scope.spawn(|| {\n            while popped.load(Ordering::Acquire) < total {\n                if let Some(value) = ring.pop() {\n                    sum.fetch_add(value as usize, Ordering::Relaxed);\n                    popped.fetch_add(1, Ordering::Release);\n                } else {\n                    std::hint::spin_loop();\n                }\n            }\n        });\n    });\n    assert_eq!(popped.load(Ordering::Acquire), total);\n    assert_eq!(sum.load(Ordering::Relaxed), total * (total - 1) / 2);\n    assert_eq!(ring.len(), 0);\n    assert!(ring.push(99));\n    assert_eq!(ring.pop(), Some(99));\n}\n";

const STREAM_TEST: &str = "#[test]\nfn streaming_stress() {\n    let mut decoder = crate::StreamDecoder::new();\n    let stream = b\"alpha\\nbeta\\ngamma\\ndelta\\n\";\n    let expected = 4usize;\n    let mut index = 0usize;\n    let mut count = 0usize;\n    let mut step = 0usize;\n    while index < stream.len() {\n        let width = 1 + (step % 3);\n        let end = (index + width).min(stream.len());\n        count += decoder.feed(&stream[index..end]);\n        index = end;\n        step += 1;\n    }\n    assert_eq!(count, expected);\n    assert_eq!(decoder.feed(b\"partial\"), 0);\n    assert_eq!(decoder.feed(b\" tail\\n\"), 1);\n    let burst: Vec<u8> = (0..60).flat_map(|item| format!(\"v{item}\\n\").into_bytes()).collect();\n    let mut burst_count = 0usize;\n    for chunk in burst.chunks(7) {\n        burst_count += decoder.feed(chunk);\n    }\n    assert_eq!(burst_count, 60);\n}\n";

struct Case {
    name: &'static str,
    signature: &'static str,
    task: &'static str,
    test_code: &'static str,
}

const CASES: &[Case] = &[
    Case {
        name: "zero_copy_parser",
        signature: "pub fn parse_packet<'a>(input: &'a [u8]) -> Result<(&'a [u8], usize), u8>",
        task: "zero-copy protocol parser: read two byte big-endian length, return payload slice and consumed bytes, reject truncated packets without allocation",
        test_code: PARSER_TEST,
    },
    Case {
        name: "atomic_spsc_ring",
        signature: "pub struct SpscRing",
        task: "lock-free single producer single consumer ring buffer with AtomicUsize head and tail, Acquire Release ordering, cache line alignment, new, push, pop and len",
        test_code: RING_TEST,
    },
    Case {
        name: "streaming_decoder",
        signature: "pub struct StreamDecoder",
        task: "streaming line decoder preserving state across arbitrary one to seven byte chunks, new and feed returning completed line count",
        test_code: STREAM_TEST,
    },
];

fn benchmark_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("bpc-hard-v3-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(root.join(".bpc"));
    root
}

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

fn check_seed_source(task: &AgentTask, source: &str, label: &str) -> bool {
    let root = benchmark_root(label);
    let agent_task = AgentTask {
        batch: 1,
        iterations: 1,
        write_target: false,
        seed_source: Some(source.to_owned()),
        ..task.clone()
    };
    let outcome = bench_brain::run_benchmark_task(&root, &agent_task);
    let _ = fs::remove_dir_all(&root);
    match outcome {
        Ok(outcome) => outcome.success,
        Err(error) => {
            eprintln!("{label} agent error: {error}");
            false
        }
    }
}

fn check_baseline(task: &AgentTask, label: &str, seed: u64) -> String {
    let root = benchmark_root(label);
    let agent_task = AgentTask {
        batch: 128,
        iterations: 8,
        write_target: false,
        seed,
        ..task.clone()
    };
    let outcome = bench_brain::run_benchmark_task(&root, &agent_task);
    let _ = fs::remove_dir_all(&root);
    match outcome {
        Ok(outcome) if outcome.success => {
            assert!(
                check_seed_source(&agent_task, &outcome.code, &format!("{label}-recheck")),
                "{label} false success"
            );
            eprintln!(
                "{label} SOLVED seed={seed} origin={} lines={}",
                outcome.solved_by,
                outcome.code.lines().count()
            );
            outcome.solved_by
        }
        Ok(outcome) => {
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

fn as_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

fn pass_at_k(n: usize, c: usize, k: usize) -> f64 {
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
        product *= as_f64(n.saturating_sub(c + index)) / as_f64(n - index);
    }
    1.0 - product
}

fn build_task(case: &Case, seed: u64) -> AgentTask {
    let mut task = AgentTask::new(CodeLanguage::Rust, "src/v3_task.rs", case.signature)
        .with_test(case.test_code)
        .with_prompt(case.task)
        .with_quality(QualityPolicy::no_alloc());
    task.seed = seed;
    task
}

#[test]
fn hard_v3_suite_metrics() {
    let base = std::env::var("BPC_V3_SEED")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(0x5eed_1234_abcd_0001)
        ^ 0x9e37_79b9_7f4a_7c15;
    let samples = bench_seeds();
    let mut pass1_sum = 0.0_f64;
    let mut pass8_sum = 0.0_f64;
    let mut nn_total = 0_usize;
    let mut ir_total = 0_usize;
    let mut cegis_total = 0_usize;
    let work = || {
        (0..CASES.len())
            .into_par_iter()
            .flat_map_iter(|index| {
                let case = &CASES[index];
                (0..samples).map(move |sample| {
                    let seed = sample_seed(base, sample);
                    let task = build_task(case, seed);
                    let label = format!("v3-{}-metric-{sample}", case.name);
                    (index, check_baseline(&task, &label, seed))
                })
            })
            .collect::<Vec<(usize, String)>>()
    };
    let results = match bench_pool::pool() {
        Some(pool) => pool.install(work),
        None => work(),
    };
    for (index, case) in CASES.iter().enumerate() {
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
        let pass1 = pass_at_k(samples, successes, 1);
        let pass8 = pass_at_k(samples, successes, 8);
        eprintln!(
            "BENCH_V3 {} pass@1={pass1:.3} pass@8={pass8:.3} successes={successes}/{samples} nn_solved={nn_solved} ir_solved={ir_solved} cegis={cegis_solved}",
            case.name
        );
        pass1_sum += pass1;
        pass8_sum += pass8;
        nn_total = nn_total.saturating_add(nn_solved);
        ir_total = ir_total.saturating_add(ir_solved);
        cegis_total = cegis_total.saturating_add(cegis_solved);
    }
    let total = f64::from(u32::try_from(CASES.len()).unwrap_or(u32::MAX));
    eprintln!(
        "BENCH_V3 TOTAL pass@1={:.3} pass@8={:.3} nn_solved={} ir_solved={} cegis={}",
        pass1_sum / total,
        pass8_sum / total,
        nn_total,
        ir_total,
        cegis_total
    );
}
