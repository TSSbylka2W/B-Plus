use crate::neuro_agent::AgentTask;
use crate::verify_pool::CodeLanguage;

const STAGES: [&[&str]; 6] = [
    &["noop_pair", "reset_pair"],
    &["add_pair", "subtract_pair"],
    &["multiply_pair", "combine_pair", "merge_pair", "mix_pair"],
    &[
        "shift_pair",
        "scale_pair",
        "offset_pair",
        "adjust_pair",
        "balance_pair",
        "weight_pair",
    ],
    &["sum_three", "fold_three", "blend_three", "compose_three"],
    &["equal_pair", "same_pair"],
];

const PROCEDURAL: [(&str, &str, &str, &str); 20] = [
    (
        "pack_byte_pair",
        "high_value: i64, low_value: i64",
        "i64",
        "let high = high_value & 255, let low = low_value & 255, return low | high << 8",
    ),
    (
        "unpack_low_field",
        "packed: i64, offset: i64",
        "i64",
        "let shift = offset & 15, let shifted = packed >> shift, return shifted & 63",
    ),
    (
        "splice_bit_window",
        "base: i64, patch: i64",
        "i64",
        "let window = patch & 31, let cleared = base & -32, return cleared | window",
    ),
    (
        "swap_halves_mix",
        "value: i64, salt: i64",
        "i64",
        "let lower = value & 65535, let upper = value >> 16 & 65535, let joined = lower << 16 | upper, return joined ^ salt",
    ),
    (
        "merge_nibble_flags",
        "flags: i64, source: i64",
        "i64",
        "let low = flags & 15, let masked = source & 15, let high = masked << 4, return low | high",
    ),
    (
        "step_lamp_machine",
        "state: i64, event: i64",
        "i64",
        "if state == 0 return 1 + (event & 1), if state == 1 return 2 - (event & 1), if state == 2 return 3, return event & 1",
    ),
    (
        "advance_gate_cycle",
        "state: i64, slip: i64",
        "i64",
        "if state == 0 return 1, if state == 1 return 2 + (slip & 1), if state == 2 return 3, return slip & 1",
    ),
    (
        "next_door_state",
        "state: i64, pulse: i64",
        "i64",
        "if state == 0 return pulse & 1, if state == 1 return 2, if state == 2 return 3, return pulse & 1",
    ),
    (
        "switch_valve_state",
        "state: i64, toggle: i64",
        "i64",
        "if state == 0 return toggle & 1, if state == 1 return 2 + (toggle & 1), if state == 2 return 3, return 1",
    ),
    (
        "route_signal_state",
        "state: i64, request: i64",
        "i64",
        "if state == 0 return request & 1, if state == 1 return 2, if state == 2 return 3 - (request & 1), return 0",
    ),
    (
        "sat_add_bounded",
        "value: i64, delta: i64",
        "i64",
        "let sum = value + delta, if sum > 1000 return 1000, if sum < -1000 return -1000, return sum",
    ),
    (
        "sat_sub_bounded",
        "value: i64, delta: i64",
        "i64",
        "let diff = value - delta, if diff < -512 return -512, if diff > 512 return 512, return diff",
    ),
    (
        "sat_mul_bounded",
        "value: i64, factor: i64",
        "i64",
        "let scaled = value * factor, if scaled > 4096 return 4096, if scaled < -4096 return -4096, return scaled",
    ),
    (
        "sat_shift_bounded",
        "value: i64, amount: i64",
        "i64",
        "let step = amount & 7, let shifted = value << step, if shifted > 2048 return 2048, if shifted < -2048 return -2048, return shifted",
    ),
    (
        "sat_avg_bounded",
        "first: i64, second: i64",
        "i64",
        "let total = first + second, let half = total / 2, if half > 250 return 250, if half < -250 return -250, return half",
    ),
    (
        "mod_safe_positive",
        "value: i64, divisor: i64",
        "i64",
        "if divisor == 0 return 0, let base = divisor & 255, if base == 0 return 0, return value % base",
    ),
    (
        "mod_wrap_offset",
        "value: i64, modulus: i64",
        "i64",
        "if modulus == 0 return 0, let base = modulus & 511, if base == 0 return 0, let raw = value % base, if raw < 0 return raw + base, return raw",
    ),
    (
        "mod_pair_sum",
        "left: i64, right: i64",
        "i64",
        "if right == 0 return 0, let base = right & 127, if base == 0 return 0, let raw = left % base, if raw < 0 return raw + base, return raw",
    ),
    (
        "mod_mul_wrap",
        "value: i64, modulus: i64",
        "i64",
        "if modulus == 0 return 0, let trimmed = modulus & 255, let base = trimmed + 1, let reduced = value % base, let square = reduced * reduced, return square % base",
    ),
    (
        "mod_bucket_edge",
        "value: i64, step: i64",
        "i64",
        "if step == 0 return 0, let unit = step & 255, if unit == 0 return 1, let bucket = value % unit, if bucket == 0 return 1, return bucket",
    ),
];

fn params_for(name: &str) -> &'static str {
    match name {
        "noop_pair" | "reset_pair" => "",
        "equal_pair" | "same_pair" => "left_value: i64, right_value: i64",
        "sum_three" | "fold_three" | "blend_three" | "compose_three" => {
            "first_value: i64, second_value: i64, third_value: i64"
        }
        _ => "first_value: i64, second_value: i64",
    }
}

fn return_for(name: &str) -> &'static str {
    if matches!(name, "equal_pair" | "same_pair") {
        "bool"
    } else {
        "i64"
    }
}

fn build_task(
    language: CodeLanguage,
    name: &str,
    params: &str,
    return_type: &str,
    spec: Option<&str>,
) -> AgentTask {
    let prefix = match language {
        CodeLanguage::Rust => "pub fn ",
        CodeLanguage::BPlus => "fn ",
    };
    let signature = format!("{prefix}{name}({params}) -> {return_type}");
    let extension = match language {
        CodeLanguage::Rust => "rs",
        CodeLanguage::BPlus => "bplus",
    };
    let target = format!("src/phase2/{}_{name}.{extension}", language.label());
    let task = AgentTask::new(language, &target, &signature);
    match spec {
        Some(text) => task.with_spec(text),
        None => task,
    }
}

fn make_task(language: CodeLanguage, name: &str) -> AgentTask {
    build_task(
        language,
        name,
        params_for(name),
        return_for(name),
        None,
    )
}

pub fn phase2_tasks() -> Vec<AgentTask> {
    let mut tasks = Vec::new();
    for stage in STAGES {
        for name in stage {
            tasks.push(make_task(CodeLanguage::BPlus, name));
            tasks.push(make_task(CodeLanguage::Rust, name));
        }
    }
    for (name, params, return_type, spec) in PROCEDURAL {
        tasks.push(build_task(
            CodeLanguage::BPlus,
            name,
            params,
            return_type,
            Some(spec),
        ));
        tasks.push(build_task(
            CodeLanguage::Rust,
            name,
            params,
            return_type,
            Some(spec),
        ));
    }
    tasks
}

#[cfg(test)]
mod tests {
    use super::phase2_tasks;
    use crate::neuro_agent_plan::plan_task;
    use std::collections::HashSet;

    #[test]
    fn builds_eighty_diverse_tasks() {
        let tasks = phase2_tasks();
        assert_eq!(tasks.len(), 80);
        let rust = tasks
            .iter()
            .filter(|task| task.language == crate::verify_pool::CodeLanguage::Rust)
            .count();
        assert_eq!(rust, 40);
        assert!(tasks.first().is_some_and(|task| task.signature.contains("()")));
        assert!(tasks.get(38).is_some_and(|task| task.signature.contains("-> bool")));
        let names: HashSet<&str> = tasks
            .iter()
            .map(|task| task.signature.as_str())
            .collect();
        assert_eq!(names.len(), 80);
    }

    #[test]
    fn procedural_tasks_compile_to_explicit_ir_rules() {
        let tasks = phase2_tasks();
        let procedural: Vec<_> = tasks.iter().filter(|task| task.task.is_some()).collect();
        assert_eq!(procedural.len(), 40);
        for task in procedural {
            let plan = plan_task(task, "");
            let parsed = crate::neuro_agent_ir_rules::parse_rules(
                task.task.as_deref().unwrap_or(""),
            );
            assert!(
                plan.ir.explicit_rules > 0,
                "{} lets={} guards={} fallback={} conds={:?}",
                task.signature,
                parsed.lets.len(),
                parsed.guards.len(),
                parsed.fallback.is_some(),
                plan.conditions
            );
            let candidates = crate::neuro_agent_ir_codegen::ir_candidates(task, &plan);
            assert_eq!(candidates.len(), 1, "{}", task.signature);
            assert!(candidates[0].lines().count() >= 3, "{}", task.signature);
        }
    }
}
