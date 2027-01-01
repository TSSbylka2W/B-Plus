mod bench_brain;
mod bench_pool;

use bpc_neuro::neuro_agent::AgentTask;
use bpc_neuro::verify_pool::CodeLanguage;
use rayon::prelude::*;
use std::fs;
use std::path::PathBuf;

struct Case {
    name: &'static str,
    signature: &'static str,
    task: &'static str,
    test_code: &'static str,
}

const CASES: &[Case] = &[
    Case {
        name: "merge_intervals",
        signature: "pub fn merge_intervals(intervals: Vec<(i64, i64)>) -> Vec<(i64, i64)>",
        task: "merge overlapping intervals: sort by start and merge intersecting or touching ranges",
        test_code: "#[test]\nfn check_merge() {\n    assert_eq!(crate::merge_intervals(vec![]), vec![]);\n    assert_eq!(crate::merge_intervals(vec![(1, 3), (2, 6), (8, 10), (15, 18)]), vec![(1, 6), (8, 10), (15, 18)]);\n    assert_eq!(crate::merge_intervals(vec![(1, 4), (4, 5)]), vec![(1, 5)]);\n    assert_eq!(crate::merge_intervals(vec![(5, 6), (1, 2)]), vec![(1, 2), (5, 6)]);\n}\n",
    },
    Case {
        name: "lcs",
        signature: "pub fn lcs(left: &str, right: &str) -> usize",
        task: "longest common subsequence dynamic programming over two strings",
        test_code: "#[test]\nfn check_lcs() {\n    assert_eq!(crate::lcs(\"abcde\", \"ace\"), 3);\n    assert_eq!(crate::lcs(\"abc\", \"abc\"), 3);\n    assert_eq!(crate::lcs(\"\", \"abc\"), 0);\n    assert_eq!(crate::lcs(\"abc\", \"def\"), 0);\n}\n",
    },
    Case {
        name: "parse_i64",
        signature: "pub fn parse_i64(input: &str) -> Option<i64>",
        task: "parse signed integer from string with whitespace, sign and overflow checks",
        test_code: "#[test]\nfn check_parse() {\n    assert_eq!(crate::parse_i64(\"42\"), Some(42));\n    assert_eq!(crate::parse_i64(\" -7 \"), Some(-7));\n    assert_eq!(crate::parse_i64(\"+12\"), Some(12));\n    assert_eq!(crate::parse_i64(\"\"), None);\n    assert_eq!(crate::parse_i64(\"12a\"), None);\n    assert_eq!(crate::parse_i64(\"9223372036854775808\"), None);\n    assert_eq!(crate::parse_i64(\"-9223372036854775808\"), Some(i64::MIN));\n}\n",
    },
    Case {
        name: "ring_buffer",
        signature: "pub struct RingBuffer",
        task: "fixed capacity RingBuffer with new, push, len and to_vec operations",
        test_code: "#[test]\nfn check_ring() {\n    let mut ring = crate::RingBuffer::new(3);\n    assert_eq!(ring.len(), 0);\n    ring.push(1);\n    ring.push(2);\n    ring.push(3);\n    assert_eq!(ring.to_vec(), vec![1, 2, 3]);\n    ring.push(4);\n    assert_eq!(ring.to_vec(), vec![2, 3, 4]);\n    assert_eq!(ring.len(), 3);\n    let mut zero = crate::RingBuffer::new(0);\n    zero.push(9);\n    assert_eq!(zero.len(), 0);\n    assert!(zero.to_vec().is_empty());\n}\n",
    },
    Case {
        name: "topo_sort",
        signature: "pub fn topo_sort(n: usize, edges: &[(usize, usize)]) -> Vec<usize>",
        task: "topological sort of directed graph using Kahn algorithm, empty vector on cycle",
        test_code: "#[test]\nfn check_topo() {\n    let order = crate::topo_sort(4, &[(0, 1), (0, 2), (1, 3), (2, 3)]);\n    assert_eq!(order.len(), 4);\n    let pos = |value: usize| order.iter().position(|item| *item == value).unwrap();\n    assert!(pos(0) < pos(1));\n    assert!(pos(0) < pos(2));\n    assert!(pos(1) < pos(3));\n    assert!(pos(2) < pos(3));\n    assert!(crate::topo_sort(3, &[(0, 1), (1, 2), (2, 0)]).is_empty());\n    assert_eq!(crate::topo_sort(1, &[]), vec![0]);\n}\n",
    },
    Case {
        name: "dijkstra",
        signature: "pub fn dijkstra(n: usize, edges: &[(usize, usize, i64)], source: usize) -> Vec<i64>",
        task: "shortest paths with Dijkstra algorithm on weighted directed graph",
        test_code: "#[test]\nfn check_dijkstra() {\n    let edges = &[(0, 1, 4), (0, 2, 1), (2, 1, 2), (1, 3, 1), (2, 3, 5)];\n    assert_eq!(crate::dijkstra(4, edges, 0), vec![0, 3, 1, 4]);\n    let unreachable = crate::dijkstra(5, edges, 0);\n    assert_eq!(unreachable[4], i64::MAX);\n}\n",
    },
    Case {
        name: "lower_bound",
        signature: "pub fn lower_bound(values: &[i64], target: i64) -> usize",
        task: "lower bound binary search returns first index with value >= target",
        test_code: "#[test]\nfn check_lower_bound() {\n    let values = &[1, 3, 3, 5, 7];\n    assert_eq!(crate::lower_bound(values, 3), 1);\n    assert_eq!(crate::lower_bound(values, 0), 0);\n    assert_eq!(crate::lower_bound(values, 8), 5);\n    assert_eq!(crate::lower_bound(&[], 4), 0);\n}\n",
    },
    Case {
        name: "kv_sum",
        signature: "pub fn kv_sum(input: &str) -> i64",
        task: "structured key=value and csv parser without allocations sums integer values",
        test_code: "#[test]\nfn check_kv_sum() {\n    assert_eq!(crate::kv_sum(\"a=1,b=2,c=3\"), 6);\n    assert_eq!(crate::kv_sum(\" a=10 , b = -4 \"), 6);\n    assert_eq!(crate::kv_sum(\"\"), 0);\n    assert_eq!(crate::kv_sum(\"x=bad,y=5\"), 5);\n    assert_eq!(crate::kv_sum(\"a=1,b=2\"), 3);\n}\n",
    },
];

fn benchmark_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "bpc-hard-bench-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(root.join(".bpc"));
    root
}

fn run_case(case: &Case, sample: usize) -> String {
    let root = benchmark_root(&format!("{}-{sample}", case.name));
    let task = AgentTask {
        batch: 4,
        iterations: 2,
        write_target: false,
        seed: u64::try_from(sample).unwrap_or(0),
        test: Some(case.test_code.to_owned()),
        task: Some(case.task.to_owned()),
        ..AgentTask::new(CodeLanguage::Rust, "src/bench.rs", case.signature)
    };
    let outcome = match bench_brain::run_benchmark_task(&root, &task) {
        Ok(outcome) => outcome,
        Err(error) => {
            eprintln!("{} sample {sample}: agent error {error}", case.name);
            let _ = fs::remove_dir_all(&root);
            return String::new();
        }
    };
    if !outcome.success {
        eprintln!(
            "{} sample {sample}: failed diagnostics={} code={}",
            case.name, outcome.diagnostics, outcome.code
        );
        let _ = fs::remove_dir_all(&root);
        return String::new();
    }
    let _ = fs::remove_dir_all(&root);
    outcome.solved_by
}

fn as_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

pub fn pass_at_k(n: usize, c: usize, k: usize) -> f64 {
    if n == 0 || k == 0 {
        return 0.0;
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

#[test]
fn hard_benchmark_suite_metrics() {
    let samples = 8_usize;
    let work = || {
        (0..CASES.len())
            .into_par_iter()
            .flat_map_iter(|index| {
                let case = &CASES[index];
                (0..samples).map(move |sample| (index, run_case(case, sample)))
            })
            .collect::<Vec<(usize, String)>>()
    };
    let results = match bench_pool::pool() {
        Some(pool) => pool.install(work),
        None => work(),
    };
    let mut pass1_sum = 0.0_f64;
    let mut pass8_sum = 0.0_f64;
    let mut nn_total = 0_usize;
    let mut ir_total = 0_usize;
    let mut cegis_total = 0_usize;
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
        pass1_sum += pass1;
        pass8_sum += pass8;
        nn_total = nn_total.saturating_add(nn_solved);
        ir_total = ir_total.saturating_add(ir_solved);
        cegis_total = cegis_total.saturating_add(cegis_solved);
        eprintln!(
            "BENCH {} pass@1={:.3} pass@8={:.3} successes={}/{} nn_solved={} ir_solved={} cegis={}",
            case.name, pass1, pass8, successes, samples, nn_solved, ir_solved, cegis_solved
        );
    }
    let total = as_f64(CASES.len());
    eprintln!(
        "BENCH TOTAL pass@1={:.3} pass@8={:.3} nn_solved={} ir_solved={} cegis={}",
        pass1_sum / total,
        pass8_sum / total,
        nn_total,
        ir_total,
        cegis_total
    );
}
