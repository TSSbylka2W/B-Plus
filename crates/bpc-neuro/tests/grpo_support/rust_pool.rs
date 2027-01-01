use bpc_neuro::neuro_agent::AgentTask;
use bpc_neuro::verify_pool::CodeLanguage;

const LOWER_BOUND_SIG: &str = "pub fn lower_bound(values: &[i64], target: i64) -> usize";
const LOWER_BOUND_TASK: &str =
    "lower bound binary search returns first index with value >= target";
const LOWER_BOUND_TEST: &str = "#[test]\nfn check_lower_bound() {\n    let values = &[1, 3, 3, 5, 7];\n    assert_eq!(crate::lower_bound(values, 3), 1);\n    assert_eq!(crate::lower_bound(values, 0), 0);\n    assert_eq!(crate::lower_bound(values, 8), 5);\n    assert_eq!(crate::lower_bound(&[], 4), 0);\n}\n";

const PARSE_SIG: &str = "pub fn parse_i64(input: &str) -> Option<i64>";
const PARSE_TASK: &str =
    "parse signed integer from string with whitespace, sign and overflow checks";
const PARSE_TEST: &str = "#[test]\nfn check_parse() {\n    assert_eq!(crate::parse_i64(\"42\"), Some(42));\n    assert_eq!(crate::parse_i64(\" -7 \"), Some(-7));\n    assert_eq!(crate::parse_i64(\"+12\"), Some(12));\n    assert_eq!(crate::parse_i64(\"\"), None);\n    assert_eq!(crate::parse_i64(\"12a\"), None);\n}\n";

struct HardCase {
    name: &'static str,
    signature: &'static str,
    task: &'static str,
    test_code: &'static str,
}

const HARD_CASES: &[HardCase] = &[
    HardCase {
        name: "rust_lower",
        signature: LOWER_BOUND_SIG,
        task: LOWER_BOUND_TASK,
        test_code: LOWER_BOUND_TEST,
    },
    HardCase {
        name: "rust_parse",
        signature: PARSE_SIG,
        task: PARSE_TASK,
        test_code: PARSE_TEST,
    },
];

fn hard_task(case: &HardCase, seed: u64) -> AgentTask {
    let mut task = AgentTask::new(CodeLanguage::Rust, "src/grpo_rust.rs", case.signature)
        .with_test(case.test_code)
        .with_prompt(case.task);
    task.seed = seed;
    task
}

pub fn tasks(seed: u64, hard_limit: usize) -> Vec<(String, AgentTask)> {
    let mut out: Vec<(String, AgentTask)> = Vec::new();
    for (index, task) in bpc_neuro::phase2_primitives::primitive_training_tasks(seed, 2)
        .into_iter()
        .enumerate()
    {
        out.push((format!("rustp{index}"), task));
    }
    for case in HARD_CASES.iter().take(hard_limit) {
        out.push((case.name.to_owned(), hard_task(case, seed)));
    }
    out
}
