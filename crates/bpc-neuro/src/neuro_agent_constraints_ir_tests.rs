use crate::decoder_guard::parse_contract;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_constraints::extract;
use crate::neuro_agent_plan::plan_task;
use crate::verify_pool_types::CodeLanguage;

fn render(task: &AgentTask, text: &str) -> Vec<String> {
    let contract = parse_contract(&task.signature);
    let hints = extract(text);
    super::semantic_candidates(task, &contract, hints, text)
}

#[test]
fn renders_text_sum_and_parse_candidates_with_while_len() {
    let sum = AgentTask::new(
        CodeLanguage::Rust,
        "src/aggregate.rs",
        "pub fn kv_sum(input: &str) -> i64",
    )
    .with_spec("structured key=value and csv parser without allocations sums integer values");
    let sources = render(&sum, sum.task.as_deref().unwrap_or(""));
    assert_eq!(sources.len(), 1);
    let source = sources.first().map_or("", String::as_str);
    assert!(
        source.contains("while sum_index < (input).len()"),
        "{source}"
    );
    assert!(
        source.contains("sum_total = sum_total + (sum_sign * sum_current)"),
        "{source}"
    );
    let parse = AgentTask::new(
        CodeLanguage::Rust,
        "src/parse.rs",
        "pub fn parse_i64(input: &str) -> Option<i64>",
    )
    .with_spec("parse signed integer from string with whitespace, sign and overflow checks");
    let sources = render(&parse, parse.task.as_deref().unwrap_or(""));
    assert_eq!(sources.len(), 1);
    let source = sources.first().map_or("", String::as_str);
    assert!(
        source.contains("while parse_index < (input).len()"),
        "{source}"
    );
    assert!(source.contains("return None;"), "{source}");
    assert!(source.contains("Some("), "{source}");
}

#[test]
fn renders_fold_and_scan_candidates_over_i64_slices() {
    let sum = AgentTask::new(
        CodeLanguage::Rust,
        "src/sum.rs",
        "pub fn sum_values(values: &[i64]) -> i64",
    )
    .with_spec("sum all values in the slice");
    let sources = render(&sum, sum.task.as_deref().unwrap_or(""));
    let source = sources.first().map_or("", String::as_str);
    assert!(
        source.contains("while fold_index < (values).len()"),
        "{source}"
    );
    assert!(
        source.contains("fold_acc = fold_acc + fold_item"),
        "{source}"
    );
    let prefix = AgentTask::new(
        CodeLanguage::Rust,
        "src/prefix.rs",
        "pub fn prefix_sums(values: &[i64]) -> Vec<i64>",
    )
    .with_spec("compute prefix sums of the slice");
    let sources = render(&prefix, prefix.task.as_deref().unwrap_or(""));
    let source = sources.first().map_or("", String::as_str);
    assert!(
        source.contains("fold_out[fold_index] = fold_acc"),
        "{source}"
    );
}

#[test]
fn renders_interval_merge_candidate_from_semantics() {
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/merge.rs",
        "pub fn merge_intervals(intervals: Vec<(i64, i64)>) -> Vec<(i64, i64)>",
    )
    .with_spec(
        "merge overlapping intervals: sort by start and merge intersecting or touching ranges",
    );
    let sources = render(&task, task.task.as_deref().unwrap_or(""));
    assert_eq!(sources.len(), 1);
    let source = sources.first().map_or("", String::as_str);
    assert!(source.contains("sort_by_key"), "{source}");
    assert!(source.contains("merged.push"), "{source}");
    let plan = plan_task(&task, "");
    let all = crate::neuro_agent_constraints::constraint_candidates(
        &task,
        &plan,
        task.task.as_deref().unwrap_or(""),
    );
    assert_eq!(all.len(), 1);
}

#[test]
fn renders_dp_graph_and_ring_buffer_constructors() {
    let lcs = AgentTask::new(
        CodeLanguage::Rust,
        "src/bench.rs",
        "pub fn lcs(left: &str, right: &str) -> usize",
    )
    .with_spec("longest common subsequence dynamic programming over two strings");
    let sources = render(&lcs, lcs.task.as_deref().unwrap_or(""));
    let source = sources.first().map_or("", String::as_str);
    assert!(source.contains("(n + 1) * (m + 1)"), "{source}");
    let topo = AgentTask::new(
        CodeLanguage::Rust,
        "src/bench.rs",
        "pub fn topo_sort(n: usize, edges: &[(usize, usize)]) -> Vec<usize>",
    )
    .with_spec("topological sort of directed graph using Kahn algorithm, empty vector on cycle");
    let sources = render(&topo, topo.task.as_deref().unwrap_or(""));
    let source = sources.first().map_or("", String::as_str);
    assert!(source.contains("indegree[edge.1] += 1"), "{source}");
    let dijkstra = AgentTask::new(
        CodeLanguage::Rust,
        "src/bench.rs",
        "pub fn dijkstra(n: usize, edges: &[(usize, usize, i64)], source: usize) -> Vec<i64>",
    )
    .with_spec("shortest paths with Dijkstra algorithm on weighted directed graph");
    let sources = render(&dijkstra, dijkstra.task.as_deref().unwrap_or(""));
    let source = sources.first().map_or("", String::as_str);
    assert!(source.contains("saturating_add(weight)"), "{source}");
    let ring = AgentTask::new(CodeLanguage::Rust, "src/bench.rs", "pub struct RingBuffer")
        .with_spec("fixed capacity RingBuffer with new, push, len and to_vec operations");
    let sources = render(&ring, ring.task.as_deref().unwrap_or(""));
    let source = sources.first().map_or("", String::as_str);
    assert!(source.contains("pub struct RingBuffer"), "{source}");
    assert!(
        source.contains("pub fn push(&mut self, value: i64)"),
        "{source}"
    );
}
