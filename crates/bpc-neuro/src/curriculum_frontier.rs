use crate::hard_exam::{BenchCase, all_cases, task_for};
use crate::neuro_agent::AgentTask;

pub const FRONTIER_MUTATIONS: usize = 100;
pub const FRONTIER_PASS_TARGET_MILLI: usize = 800;
pub const FRONTIER_ROUNDS: usize = 3;

pub fn find_case(class: &str) -> Option<&'static BenchCase> {
    all_cases().into_iter().find(|case| {
        let full = format!("{}:{}", case.suite, case.name);
        class == full || class == case.name || class.ends_with(&format!(":{}", case.name))
    })
}

fn brace_delta(line: &str) -> i32 {
    let mut delta = 0_i32;
    for ch in line.chars() {
        if ch == '{' {
            delta += 1;
        } else if ch == '}' {
            delta -= 1;
        }
    }
    delta
}

fn split_statements(body: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut current = Vec::new();
    let mut depth = 0_i32;
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        depth += brace_delta(trimmed);
        current.push(line);
        if depth <= 0 && (trimmed.ends_with(';') || trimmed.ends_with('}')) {
            statements.push(current.join("\n"));
            current.clear();
            depth = 0;
        }
    }
    if !current.is_empty() {
        statements.push(current.join("\n"));
    }
    statements
}

pub fn simplified_test(test_code: &str, keep: usize) -> Option<String> {
    let lines: Vec<&str> = test_code.lines().collect();
    let open = lines
        .iter()
        .position(|line| line.contains("fn ") && line.trim_end().ends_with('{'))?;
    let close = lines.iter().rposition(|line| line.trim() == "}")?;
    if close <= open {
        return None;
    }
    let body = lines.get(open.saturating_add(1)..close)?.join("\n");
    let statements = split_statements(&body);
    if statements.is_empty() {
        return None;
    }
    let limit = keep.clamp(1, statements.len());
    let mut out = lines.get(..=open)?.join("\n");
    out.push('\n');
    out.push_str(&statements[..limit].join("\n"));
    out.push_str("\n}\n");
    Some(out)
}

pub fn frontier_variants(class: &str, seed: u64, count: usize) -> Vec<AgentTask> {
    let Some(case) = find_case(class) else {
        return crate::weak_class_cycle::training_tasks_for(class, seed, count);
    };
    let lines: Vec<&str> = case.test_code.lines().collect();
    let open = lines
        .iter()
        .position(|line| line.contains("fn ") && line.trim_end().ends_with('{'))
        .unwrap_or(0);
    let close = lines
        .iter()
        .rposition(|line| line.trim() == "}")
        .unwrap_or(0);
    let body = lines
        .get(open.saturating_add(1)..close)
        .map_or_else(String::new, |slice| slice.join("\n"));
    let total = split_statements(&body).len().max(1);
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let variant_seed = seed.wrapping_add(
            u64::try_from(index)
                .unwrap_or(0)
                .wrapping_mul(0x9e37_79b9_7f4a_7c15),
        );
        let keep = if total <= 1 {
            1
        } else {
            let span = total.saturating_sub(1);
            1 + (index % span)
        };
        let mut task = task_for(case, variant_seed, 8, 2);
        if let Some(test) = simplified_test(case.test_code, keep) {
            task.test = Some(test);
        }
        task.task = Some(format!(
            "{} simplified frontier variant {index} with {keep} of {total} checks: use shorter inputs, fewer conditions, and one loop instead of two",
            case.task
        ));
        out.push(task);
    }
    out
}

pub fn full_task(class: &str, seed: u64, batch: usize, iterations: usize) -> Option<AgentTask> {
    find_case(class).map(|case| task_for(case, seed, batch.max(1), iterations.max(1)))
}

pub fn pass_rate_milli(passed: usize, total: usize) -> usize {
    if total == 0 {
        return 0;
    }
    passed.saturating_mul(1000) / total
}

#[cfg(test)]
mod tests {
    use super::{
        FRONTIER_MUTATIONS, find_case, frontier_variants, full_task, pass_rate_milli,
        simplified_test,
    };

    #[test]
    fn generates_hundred_simplified_variants_around_case() {
        let case = find_case("hard_benchmark:lcs").expect("lcs case");
        let full_lines = case.test_code.lines().count();
        let short = simplified_test(case.test_code, 1).expect("simplified test");
        assert!(short.lines().count() < full_lines);
        assert!(short.contains("#[test]"));
        assert!(short.contains("fn check_lcs"));
        let variants = frontier_variants("hard_benchmark:lcs", 7, FRONTIER_MUTATIONS);
        assert_eq!(variants.len(), FRONTIER_MUTATIONS);
        assert!(variants.iter().all(|task| task.test.is_some()));
        assert!(variants.iter().all(|task| task.signature.contains("lcs")));
        assert!(variants.iter().any(|task| {
            task.task
                .as_deref()
                .is_some_and(|text| text.contains("simplified frontier"))
        }));
    }

    #[test]
    fn resolves_suite_short_and_unknown_classes() {
        assert!(find_case("streaming_decoder").is_some());
        assert!(full_task("hard_v3:streaming_decoder", 5, 4, 2).is_some());
        assert_eq!(pass_rate_milli(8, 10), 800);
        assert!(pass_rate_milli(7, 10) < 800);
    }
}
