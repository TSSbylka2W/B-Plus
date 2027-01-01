use crate::brain_model::{BrainModel, BrainShape};
use crate::neuro_agent::{AgentTask, QualityPolicy, run_agent_task_on_brain};
use crate::verify_pool_types::CodeLanguage;
use crate::weak_class_cycle::WeakClass;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BenchCase {
    pub suite: &'static str,
    pub name: &'static str,
    pub signature: &'static str,
    pub task: &'static str,
    pub test_code: &'static str,
    pub no_alloc: bool,
}

pub const HARD_BENCHMARK_CASES: &[BenchCase] = &[
    BenchCase {
        suite: "hard_benchmark",
        name: "merge_intervals",
        signature: "pub fn merge_intervals(intervals: Vec<(i64, i64)>) -> Vec<(i64, i64)>",
        task: "merge overlapping intervals: sort by start and merge intersecting or touching ranges",
        test_code: "#[test]\nfn check_merge() {\n    assert_eq!(crate::merge_intervals(vec![]), vec![]);\n    assert_eq!(crate::merge_intervals(vec![(1, 3), (2, 6), (8, 10), (15, 18)]), vec![(1, 6), (8, 10), (15, 18)]);\n    assert_eq!(crate::merge_intervals(vec![(1, 4), (4, 5)]), vec![(1, 5)]);\n    assert_eq!(crate::merge_intervals(vec![(5, 6), (1, 2)]), vec![(1, 2), (5, 6)]);\n}\n",
        no_alloc: false,
    },
    BenchCase {
        suite: "hard_benchmark",
        name: "lcs",
        signature: "pub fn lcs(left: &str, right: &str) -> usize",
        task: "longest common subsequence dynamic programming over two strings",
        test_code: "#[test]\nfn check_lcs() {\n    assert_eq!(crate::lcs(\"abcde\", \"ace\"), 3);\n    assert_eq!(crate::lcs(\"abc\", \"abc\"), 3);\n    assert_eq!(crate::lcs(\"\", \"abc\"), 0);\n    assert_eq!(crate::lcs(\"abc\", \"def\"), 0);\n}\n",
        no_alloc: false,
    },
    BenchCase {
        suite: "hard_benchmark",
        name: "parse_i64",
        signature: "pub fn parse_i64(input: &str) -> Option<i64>",
        task: "parse signed integer from string with whitespace, sign and overflow checks",
        test_code: "#[test]\nfn check_parse() {\n    assert_eq!(crate::parse_i64(\"42\"), Some(42));\n    assert_eq!(crate::parse_i64(\" -7 \"), Some(-7));\n    assert_eq!(crate::parse_i64(\"+12\"), Some(12));\n    assert_eq!(crate::parse_i64(\"\"), None);\n    assert_eq!(crate::parse_i64(\"12a\"), None);\n    assert_eq!(crate::parse_i64(\"9223372036854775808\"), None);\n    assert_eq!(crate::parse_i64(\"-9223372036854775808\"), Some(i64::MIN));\n}\n",
        no_alloc: false,
    },
    BenchCase {
        suite: "hard_benchmark",
        name: "ring_buffer",
        signature: "pub struct RingBuffer",
        task: "fixed capacity RingBuffer with new, push, len and to_vec operations",
        test_code: "#[test]\nfn check_ring() {\n    let mut ring = crate::RingBuffer::new(3);\n    assert_eq!(ring.len(), 0);\n    ring.push(1);\n    ring.push(2);\n    ring.push(3);\n    assert_eq!(ring.to_vec(), vec![1, 2, 3]);\n    ring.push(4);\n    assert_eq!(ring.to_vec(), vec![2, 3, 4]);\n    assert_eq!(ring.len(), 3);\n    let mut zero = crate::RingBuffer::new(0);\n    zero.push(9);\n    assert_eq!(zero.len(), 0);\n    assert!(zero.to_vec().is_empty());\n}\n",
        no_alloc: false,
    },
    BenchCase {
        suite: "hard_benchmark",
        name: "topo_sort",
        signature: "pub fn topo_sort(n: usize, edges: &[(usize, usize)]) -> Vec<usize>",
        task: "topological sort of directed graph using Kahn algorithm, empty vector on cycle",
        test_code: "#[test]\nfn check_topo() {\n    let order = crate::topo_sort(4, &[(0, 1), (0, 2), (1, 3), (2, 3)]);\n    assert_eq!(order.len(), 4);\n    let pos = |value: usize| order.iter().position(|item| *item == value).unwrap();\n    assert!(pos(0) < pos(1));\n    assert!(pos(0) < pos(2));\n    assert!(pos(1) < pos(3));\n    assert!(pos(2) < pos(3));\n    assert!(crate::topo_sort(3, &[(0, 1), (1, 2), (2, 0)]).is_empty());\n    assert_eq!(crate::topo_sort(1, &[]), vec![0]);\n}\n",
        no_alloc: false,
    },
    BenchCase {
        suite: "hard_benchmark",
        name: "dijkstra",
        signature: "pub fn dijkstra(n: usize, edges: &[(usize, usize, i64)], source: usize) -> Vec<i64>",
        task: "shortest paths with Dijkstra algorithm on weighted directed graph",
        test_code: "#[test]\nfn check_dijkstra() {\n    let edges = &[(0, 1, 4), (0, 2, 1), (2, 1, 2), (1, 3, 1), (2, 3, 5)];\n    assert_eq!(crate::dijkstra(4, edges, 0), vec![0, 3, 1, 4]);\n    let unreachable = crate::dijkstra(5, edges, 0);\n    assert_eq!(unreachable[4], i64::MAX);\n}\n",
        no_alloc: false,
    },
    BenchCase {
        suite: "hard_benchmark",
        name: "lower_bound",
        signature: "pub fn lower_bound(values: &[i64], target: i64) -> usize",
        task: "lower bound binary search returns first index with value >= target",
        test_code: "#[test]\nfn check_lower_bound() {\n    let values = &[1, 3, 3, 5, 7];\n    assert_eq!(crate::lower_bound(values, 3), 1);\n    assert_eq!(crate::lower_bound(values, 0), 0);\n    assert_eq!(crate::lower_bound(values, 8), 5);\n    assert_eq!(crate::lower_bound(&[], 4), 0);\n}\n",
        no_alloc: false,
    },
    BenchCase {
        suite: "hard_benchmark",
        name: "kv_sum",
        signature: "pub fn kv_sum(input: &str) -> i64",
        task: "structured key=value and csv parser without allocations sums integer values",
        test_code: "#[test]\nfn check_kv_sum() {\n    assert_eq!(crate::kv_sum(\"a=1,b=2,c=3\"), 6);\n    assert_eq!(crate::kv_sum(\" a=10 , b = -4 \"), 6);\n    assert_eq!(crate::kv_sum(\"\"), 0);\n    assert_eq!(crate::kv_sum(\"x=bad,y=5\"), 5);\n    assert_eq!(crate::kv_sum(\"a=1,b=2\"), 3);\n}\n",
        no_alloc: false,
    },
];

pub const HARD_V3_CASES: &[BenchCase] = &[
    BenchCase {
        suite: "hard_v3",
        name: "zero_copy_parser",
        signature: "pub fn parse_packet<'a>(input: &'a [u8]) -> Result<(&'a [u8], usize), u8>",
        task: "zero-copy protocol parser: read two byte big-endian length, return payload slice and consumed bytes, reject truncated packets without allocation",
        test_code: "#[test]\nfn parser_stress() {\n    let payload = b\"zero-copy-frame\";\n    let mut packet = vec![0u8, payload.len() as u8];\n    packet.extend_from_slice(payload);\n    let (slice, consumed) = crate::parse_packet(&packet).unwrap();\n    assert_eq!(slice, payload);\n    assert_eq!(consumed, packet.len());\n    assert!(std::ptr::eq(slice.as_ptr(), packet[2..].as_ptr()));\n    assert!(crate::parse_packet(&packet[..1]).is_err());\n    for cut in 0..packet.len() {\n        assert!(crate::parse_packet(&packet[..cut]).is_err());\n    }\n    let mut packet2 = vec![0u8, 200u8];\n    packet2.extend(std::iter::repeat(7u8).take(200));\n    let (slice2, consumed2) = crate::parse_packet(&packet2).unwrap();\n    assert_eq!(slice2.len(), 200);\n    assert!(slice2.iter().all(|byte| *byte == 7));\n    assert_eq!(consumed2, 202);\n    let mut empty = vec![0u8, 0u8];\n    let (slice3, consumed3) = crate::parse_packet(&empty).unwrap();\n    assert!(slice3.is_empty());\n    assert_eq!(consumed3, 2);\n    empty.clear();\n}\n",
        no_alloc: true,
    },
    BenchCase {
        suite: "hard_v3",
        name: "atomic_spsc_ring",
        signature: "pub struct SpscRing",
        task: "lock-free single producer single consumer ring buffer with AtomicUsize head and tail, Acquire Release ordering, cache line alignment, new, push, pop and len",
        test_code: "#[test]\nfn spsc_stress() {\n    use std::sync::atomic::{AtomicUsize, Ordering};\n    let ring = crate::SpscRing::new(64);\n    let total = 4000usize;\n    let sum = AtomicUsize::new(0);\n    let popped = AtomicUsize::new(0);\n    std::thread::scope(|scope| {\n        scope.spawn(|| {\n            for value in 0..total {\n                while !ring.push(value as u64) {\n                    std::hint::spin_loop();\n                }\n            }\n        });\n        scope.spawn(|| {\n            while popped.load(Ordering::Acquire) < total {\n                if let Some(value) = ring.pop() {\n                    sum.fetch_add(value as usize, Ordering::Relaxed);\n                    popped.fetch_add(1, Ordering::Release);\n                } else {\n                    std::hint::spin_loop();\n                }\n            }\n        });\n    });\n    assert_eq!(popped.load(Ordering::Acquire), total);\n    assert_eq!(sum.load(Ordering::Relaxed), total * (total - 1) / 2);\n    assert_eq!(ring.len(), 0);\n    assert!(ring.push(99));\n    assert_eq!(ring.pop(), Some(99));\n}\n",
        no_alloc: false,
    },
    BenchCase {
        suite: "hard_v3",
        name: "streaming_decoder",
        signature: "pub struct StreamDecoder",
        task: "streaming line decoder preserving state across arbitrary one to seven byte chunks, new and feed returning completed line count",
        test_code: "#[test]\nfn streaming_stress() {\n    let mut decoder = crate::StreamDecoder::new();\n    let stream = b\"alpha\\nbeta\\ngamma\\ndelta\\n\";\n    let expected = 4usize;\n    let mut index = 0usize;\n    let mut count = 0usize;\n    let mut step = 0usize;\n    while index < stream.len() {\n        let width = 1 + (step % 3);\n        let end = (index + width).min(stream.len());\n        count += decoder.feed(&stream[index..end]);\n        index = end;\n        step += 1;\n    }\n    assert_eq!(count, expected);\n    assert_eq!(decoder.feed(b\"partial\"), 0);\n    assert_eq!(decoder.feed(b\" tail\\n\"), 1);\n    let burst: Vec<u8> = (0..60).flat_map(|item| format!(\"v{item}\\n\").into_bytes()).collect();\n    let mut burst_count = 0usize;\n    for chunk in burst.chunks(7) {\n        burst_count += decoder.feed(chunk);\n    }\n    assert_eq!(burst_count, 60);\n}\n",
        no_alloc: false,
    },
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExamConfig {
    pub samples: usize,
    pub batch: usize,
    pub iterations: usize,
    pub seed: u64,
}

impl Default for ExamConfig {
    fn default() -> Self {
        Self {
            samples: 1,
            batch: 16,
            iterations: 2,
            seed: 0x5eed_1234_abcd_0001,
        }
    }
}

pub fn all_cases() -> Vec<&'static BenchCase> {
    HARD_BENCHMARK_CASES
        .iter()
        .chain(HARD_V3_CASES.iter())
        .collect()
}

pub fn task_for(case: &BenchCase, seed: u64, batch: usize, iterations: usize) -> AgentTask {
    let mut task = AgentTask::new(CodeLanguage::Rust, "src/exam_task.rs", case.signature)
        .with_test(case.test_code)
        .with_prompt(case.task)
        .with_quality(QualityPolicy::no_alloc());
    if !case.no_alloc {
        task.quality = QualityPolicy::default();
    }
    task.batch = batch.max(1);
    task.iterations = iterations.max(1);
    task.write_target = false;
    task.seed = seed;
    task
}

fn exam_root(case: &BenchCase, sample: usize) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "bpc-exam-{}-{sample}-{}",
        case.name,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(root.join(".bpc"));
    root
}

fn case_seed(base: u64, sample: usize) -> u64 {
    base.wrapping_add(
        u64::try_from(sample)
            .unwrap_or(0)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15),
    )
}

fn exam_brain(root: &Path) -> BrainModel {
    BrainModel::load_for_root(root).unwrap_or_else(|_| BrainModel {
        shape: BrainShape {
            neurons: 1,
            layers: 1,
        },
        weights: vec![0],
    })
}

fn compile_failed(diagnostics: &str) -> bool {
    diagnostics.contains("E-RUST")
        || diagnostics.contains("E-ORACLE-RUSTC")
        || diagnostics.contains("E03")
        || diagnostics.contains("E04")
        || diagnostics.contains("E05")
        || diagnostics.contains("E06")
        || diagnostics.contains("expected item")
}

pub fn evaluate_case(root: &Path, case: &BenchCase, config: &ExamConfig) -> WeakClass {
    let mut nn_solved = 0_usize;
    let mut total = 0_usize;
    let mut partial = 0_usize;
    let mut compiled = 0_usize;
    let baseline = exam_brain(root);
    for sample in 0..config.samples.max(1) {
        let seed = case_seed(config.seed, sample);
        let scratch = exam_root(case, sample);
        let task = task_for(case, seed, config.batch, config.iterations);
        let mut brain = baseline.clone();
        let mut sample_partial = false;
        let mut sample_compiled = false;
        let solved = match run_agent_task_on_brain(&scratch, &task, &mut brain) {
            Ok(outcome) => {
                if !outcome.success {
                    sample_partial = outcome.diagnostics.contains("E-ORACLE-TEST");
                    sample_compiled = sample_partial
                        || (!outcome.code.trim().is_empty()
                            && !compile_failed(&outcome.diagnostics));
                }
                outcome.success && outcome.solved_by != "ir"
            }
            Err(_) => false,
        };
        let _ = fs::remove_dir_all(&scratch);
        if solved {
            nn_solved = nn_solved.saturating_add(1);
        } else {
            if sample_partial {
                partial = partial.saturating_add(1);
            }
            if sample_compiled {
                compiled = compiled.saturating_add(1);
            }
        }
        total = total.saturating_add(1);
    }
    WeakClass {
        name: format!("{}:{}", case.suite, case.name),
        nn_solved,
        total,
        partial,
        compiled,
    }
}

pub fn run_exam(root: &Path, config: &ExamConfig) -> Vec<WeakClass> {
    all_cases()
        .into_iter()
        .map(|case| evaluate_case(root, case, config))
        .collect()
}

pub fn nn_total(outcomes: &[WeakClass]) -> usize {
    outcomes.iter().map(|item| item.nn_solved).sum()
}

#[cfg(test)]
mod tests {
    use super::{HARD_BENCHMARK_CASES, HARD_V3_CASES, all_cases, task_for};

    #[test]
    fn exposes_hard_benchmark_and_v3_cases() {
        assert_eq!(HARD_BENCHMARK_CASES.len(), 8);
        assert_eq!(HARD_V3_CASES.len(), 3);
        assert_eq!(all_cases().len(), 11);
        let task = task_for(&HARD_V3_CASES[0], 7, 4, 2);
        assert!(task.quality.zero_alloc);
        assert!(task.test.is_some());
        assert_eq!(task.seed, 7);
    }
}
