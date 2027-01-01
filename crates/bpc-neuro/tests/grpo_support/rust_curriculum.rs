use bpc_neuro::code_tokenizer::CodeTokenizer;
use bpc_neuro::distill_data::prompt_text;
use bpc_neuro::neuro_agent::AgentTask;
use bpc_neuro::neuro_agent_prompt;
use bpc_neuro::verify_pool::CodeLanguage;
use std::fs;
use std::path::Path;

use super::replay;

const CURRICULUM_VERSION: &str = ".curriculum_v1";

struct Micro {
    name: &'static str,
    stage: u8,
    signature: &'static str,
    task: &'static str,
    test_code: &'static str,
    reference: &'static str,
}

const MICROS: &[Micro] = &[
    Micro {
        name: "stage_add",
        stage: 1,
        signature: "pub fn stage_add(a: i64, b: i64) -> i64",
        task: "return the sum of two i64 values",
        test_code: "[test]\nfn check_add() {\n    assert_eq!(crate::stage_add(2, 3), 5);\n    assert_eq!(crate::stage_add(-4, 4), 0);\n}\n",
        reference: r"pub fn stage_add(a: i64, b: i64) -> i64 {
    a + b
}",
    },
    Micro {
        name: "stage_diff",
        stage: 1,
        signature: "pub fn stage_diff(a: i64, b: i64) -> i64",
        task: "return a minus b for two i64 values",
        test_code: "[test]\nfn check_diff() {\n    assert_eq!(crate::stage_diff(5, 3), 2);\n    assert_eq!(crate::stage_diff(3, 5), -2);\n}\n",
        reference: r"pub fn stage_diff(a: i64, b: i64) -> i64 {
    a - b
}",
    },
    Micro {
        name: "stage_mul",
        stage: 1,
        signature: "pub fn stage_mul(a: i64, b: i64) -> i64",
        task: "return the product of two i64 values",
        test_code: "[test]\nfn check_mul() {\n    assert_eq!(crate::stage_mul(6, 7), 42);\n    assert_eq!(crate::stage_mul(-3, 4), -12);\n}\n",
        reference: r"pub fn stage_mul(a: i64, b: i64) -> i64 {
    a * b
}",
    },
    Micro {
        name: "stage_max",
        stage: 1,
        signature: "pub fn stage_max(a: i64, b: i64) -> i64",
        task: "return the larger of two i64 values",
        test_code: "[test]\nfn check_max() {\n    assert_eq!(crate::stage_max(2, 9), 9);\n    assert_eq!(crate::stage_max(7, 7), 7);\n}\n",
        reference: r"pub fn stage_max(a: i64, b: i64) -> i64 {
    if a > b { a } else { b }
}",
    },
    Micro {
        name: "stage_min",
        stage: 1,
        signature: "pub fn stage_min(a: i64, b: i64) -> i64",
        task: "return the smaller of two i64 values",
        test_code: "[test]\nfn check_min() {\n    assert_eq!(crate::stage_min(2, 9), 2);\n    assert_eq!(crate::stage_min(-1, -5), -5);\n}\n",
        reference: r"pub fn stage_min(a: i64, b: i64) -> i64 {
    if a < b { a } else { b }
}",
    },
    Micro {
        name: "stage_abs",
        stage: 1,
        signature: "pub fn stage_abs(x: i64) -> i64",
        task: "return the absolute value of x",
        test_code: "[test]\nfn check_abs() {\n    assert_eq!(crate::stage_abs(-7), 7);\n    assert_eq!(crate::stage_abs(5), 5);\n    assert_eq!(crate::stage_abs(0), 0);\n}\n",
        reference: r"pub fn stage_abs(x: i64) -> i64 {
    if x < 0 { -x } else { x }
}",
    },
    Micro {
        name: "stage_is_even",
        stage: 2,
        signature: "pub fn stage_is_even(x: i64) -> bool",
        task: "return true when x is divisible by two",
        test_code: "[test]\nfn check_even() {\n    assert!(crate::stage_is_even(4));\n    assert!(crate::stage_is_even(0));\n    assert!(!crate::stage_is_even(7));\n}\n",
        reference: r"pub fn stage_is_even(x: i64) -> bool {
    x % 2 == 0
}",
    },
    Micro {
        name: "stage_sign",
        stage: 2,
        signature: "pub fn stage_sign(x: i64) -> i64",
        task: "return 1 for positive, -1 for negative and 0 for zero",
        test_code: "[test]\nfn check_sign() {\n    assert_eq!(crate::stage_sign(5), 1);\n    assert_eq!(crate::stage_sign(-3), -1);\n    assert_eq!(crate::stage_sign(0), 0);\n}\n",
        reference: r"pub fn stage_sign(x: i64) -> i64 {
    if x > 0 { 1 } else if x < 0 { -1 } else { 0 }
}",
    },
    Micro {
        name: "stage_clamp",
        stage: 2,
        signature: "pub fn stage_clamp(x: i64, low: i64, high: i64) -> i64",
        task: "clamp x into the inclusive range low to high",
        test_code: "[test]\nfn check_clamp() {\n    assert_eq!(crate::stage_clamp(5, 0, 10), 5);\n    assert_eq!(crate::stage_clamp(-1, 0, 10), 0);\n    assert_eq!(crate::stage_clamp(20, 0, 10), 10);\n}\n",
        reference: r"pub fn stage_clamp(x: i64, low: i64, high: i64) -> i64 {
    if x < low { low } else if x > high { high } else { x }
}",
    },
    Micro {
        name: "stage_between",
        stage: 2,
        signature: "pub fn stage_between(x: i64, low: i64, high: i64) -> bool",
        task: "return true when x is inside the inclusive range low to high",
        test_code: "[test]\nfn check_between() {\n    assert!(crate::stage_between(5, 0, 10));\n    assert!(crate::stage_between(0, 0, 10));\n    assert!(!crate::stage_between(11, 0, 10));\n}\n",
        reference: r"pub fn stage_between(x: i64, low: i64, high: i64) -> bool {
    x >= low && x <= high
}",
    },
    Micro {
        name: "stage_sum_to",
        stage: 3,
        signature: "pub fn stage_sum_to(n: i64) -> i64",
        task: "sum all integers from one through n with a while loop",
        test_code: "[test]\nfn check_sum_to() {\n    assert_eq!(crate::stage_sum_to(5), 15);\n    assert_eq!(crate::stage_sum_to(1), 1);\n    assert_eq!(crate::stage_sum_to(0), 0);\n}\n",
        reference: r"pub fn stage_sum_to(n: i64) -> i64 {
    let mut total: i64 = 0;
    let mut i: i64 = 1;
    while i <= n {
        total += i;
        i += 1;
    }
    total
}",
    },
    Micro {
        name: "stage_factorial",
        stage: 3,
        signature: "pub fn stage_factorial(n: i64) -> i64",
        task: "compute n factorial with a loop and define zero factorial as one",
        test_code: "[test]\nfn check_factorial() {\n    assert_eq!(crate::stage_factorial(0), 1);\n    assert_eq!(crate::stage_factorial(5), 120);\n    assert_eq!(crate::stage_factorial(6), 720);\n}\n",
        reference: r"pub fn stage_factorial(n: i64) -> i64 {
    let mut total: i64 = 1;
    let mut i: i64 = 2;
    while i <= n {
        total *= i;
        i += 1;
    }
    total
}",
    },
    Micro {
        name: "stage_count_multiples",
        stage: 3,
        signature: "pub fn stage_count_multiples(limit: i64, step: i64) -> i64",
        task: "count positive multiples of step that are at most limit",
        test_code: "[test]\nfn check_multiples() {\n    assert_eq!(crate::stage_count_multiples(10, 3), 3);\n    assert_eq!(crate::stage_count_multiples(7, 7), 1);\n    assert_eq!(crate::stage_count_multiples(5, 10), 0);\n}\n",
        reference: r"pub fn stage_count_multiples(limit: i64, step: i64) -> i64 {
    let mut count: i64 = 0;
    let mut value: i64 = step;
    while value <= limit {
        count += 1;
        value += step;
    }
    count
}",
    },
    Micro {
        name: "stage_pow",
        stage: 3,
        signature: "pub fn stage_pow(base: i64, exp: i64) -> i64",
        task: "raise base to a non negative power with a loop",
        test_code: "[test]\nfn check_pow() {\n    assert_eq!(crate::stage_pow(2, 10), 1024);\n    assert_eq!(crate::stage_pow(5, 0), 1);\n    assert_eq!(crate::stage_pow(3, 4), 81);\n}\n",
        reference: r"pub fn stage_pow(base: i64, exp: i64) -> i64 {
    let mut result: i64 = 1;
    let mut i: i64 = 0;
    while i < exp {
        result *= base;
        i += 1;
    }
    result
}",
    },
    Micro {
        name: "stage_digit_sum",
        stage: 3,
        signature: "pub fn stage_digit_sum(value: i64) -> i64",
        task: "sum decimal digits of a non negative value",
        test_code: "[test]\nfn check_digit_sum() {\n    assert_eq!(crate::stage_digit_sum(123), 6);\n    assert_eq!(crate::stage_digit_sum(0), 0);\n    assert_eq!(crate::stage_digit_sum(9999), 36);\n}\n",
        reference: r"pub fn stage_digit_sum(value: i64) -> i64 {
    let mut x: i64 = value;
    let mut total: i64 = 0;
    while x > 0 {
        total += x % 10;
        x /= 10;
    }
    total
}",
    },
    Micro {
        name: "stage_sum_slice",
        stage: 4,
        signature: "pub fn stage_sum_slice(values: &[i64]) -> i64",
        task: "sum every element of a slice of integers",
        test_code: "[test]\nfn check_sum_slice() {\n    assert_eq!(crate::stage_sum_slice(&[1, 2, 3]), 6);\n    assert_eq!(crate::stage_sum_slice(&[]), 0);\n}\n",
        reference: r"pub fn stage_sum_slice(values: &[i64]) -> i64 {
    let mut total: i64 = 0;
    for item in values {
        total += *item;
    }
    total
}",
    },
    Micro {
        name: "stage_count_positive",
        stage: 4,
        signature: "pub fn stage_count_positive(values: &[i64]) -> usize",
        task: "count strictly positive elements in a slice",
        test_code: "[test]\nfn check_count_positive() {\n    assert_eq!(crate::stage_count_positive(&[1, -2, 3, 0]), 2);\n    assert_eq!(crate::stage_count_positive(&[]), 0);\n}\n",
        reference: r"pub fn stage_count_positive(values: &[i64]) -> usize {
    let mut count: usize = 0;
    for item in values {
        if *item > 0 {
            count += 1;
        }
    }
    count
}",
    },
    Micro {
        name: "stage_max_slice",
        stage: 4,
        signature: "pub fn stage_max_slice(values: &[i64]) -> i64",
        task: "return the largest element of a non empty slice",
        test_code: "[test]\nfn check_max_slice() {\n    assert_eq!(crate::stage_max_slice(&[3, 9, 2]), 9);\n    assert_eq!(crate::stage_max_slice(&[-5, -2]), -2);\n    assert_eq!(crate::stage_max_slice(&[4]), 4);\n}\n",
        reference: r"pub fn stage_max_slice(values: &[i64]) -> i64 {
    let mut best: i64 = i64::MIN;
    for item in values {
        if *item > best {
            best = *item;
        }
    }
    best
}",
    },
];

fn micro_task(case: &Micro, seed: u64) -> AgentTask {
    let mut task = AgentTask::new(CodeLanguage::Rust, "src/grpo_micro.rs", case.signature)
        .with_test(case.test_code)
        .with_prompt(case.task);
    task.seed = seed;
    task
}

pub fn tasks(seed: u64) -> Vec<(String, AgentTask)> {
    MICROS
        .iter()
        .map(|case| (format!("micro_{}", case.name), micro_task(case, seed)))
        .collect()
}

pub fn tasks_up_to(seed: u64, stage: u8) -> Vec<(String, AgentTask)> {
    MICROS
        .iter()
        .filter(|case| case.stage <= stage)
        .map(|case| (format!("micro_{}", case.name), micro_task(case, seed)))
        .collect()
}

pub fn seed_once(dir: &Path, tokenizer: &CodeTokenizer) {
    let marker = dir.join(CURRICULUM_VERSION);
    if marker.exists() {
        return;
    }
    let _ = fs::create_dir_all(dir);
    for case in MICROS {
        let task = micro_task(case, 0);
        let prompt = prompt_text(&task);
        let tokens = neuro_agent_prompt::token_ids(
            CodeLanguage::Rust,
            case.signature,
            case.task,
            "",
            "",
            tokenizer,
        );
        replay::record_win(
            dir,
            0,
            case.name,
            "curriculum",
            &prompt,
            &tokens,
            case.reference,
        );
    }
    let _ = fs::write(&marker, "1");
}

#[cfg(test)]
#[path = "rust_curriculum_tests.rs"]
mod tests;
