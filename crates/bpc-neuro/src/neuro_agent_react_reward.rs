use crate::neuro_agent::AgentTask;
use crate::neuro_agent_plan::TaskPlan;

fn semantic_diagnostics_clean(reward: &crate::verify_pool_types::Reward) -> bool {
    !reward
        .diagnostics
        .iter()
        .any(|diag| diag.code.contains("E0532") || diag.code.contains("E0308"))
}

fn signature_params(signature: &str) -> Vec<String> {
    let Some(open) = signature.find('(') else {
        return Vec::new();
    };
    let Some(close_rel) = signature.get(open..).and_then(|text| text.find(')')) else {
        return Vec::new();
    };
    let close = open.saturating_add(close_rel);
    let inner = signature.get(open.saturating_add(1)..close).unwrap_or("");
    inner
        .split(',')
        .filter_map(|part| {
            let head = part.split(':').next()?.trim();
            let raw = head.split_whitespace().last()?.trim();
            let name = raw.trim_start_matches('&').trim();
            (!name.is_empty()).then(|| name.to_owned())
        })
        .collect()
}

fn word_used(body: &str, name: &str) -> bool {
    body.split(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
        .any(|token| token == name)
}

fn unused_param_count(task: &AgentTask, source: &str) -> usize {
    let params = signature_params(&task.signature);
    let body = source
        .find('{')
        .map_or("", |index| source.get(index..).unwrap_or(""));
    params.iter().filter(|name| word_used(body, name)).count()
}

fn numeric_tokens(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    for character in text.chars() {
        if character.is_ascii_digit() {
            current.push(character);
        } else if !current.is_empty() {
            if !out.contains(&current) {
                out.push(current.clone());
            }
            current.clear();
        }
    }
    if !current.is_empty() && !out.contains(&current) {
        out.push(current);
    }
    out
}

fn structure_feature_count(plan: &TaskPlan, source: &str) -> usize {
    let body = source
        .find('{')
        .map_or("", |index| source.get(index..).unwrap_or(""));
    let mut plan_numbers: Vec<String> = Vec::new();
    for text in plan.constants.iter().chain(plan.conditions.iter()) {
        for token in numeric_tokens(text) {
            if !plan_numbers.contains(&token) {
                plan_numbers.push(token);
            }
        }
    }
    let matched = plan_numbers
        .iter()
        .filter(|token| word_used(body, token))
        .count();
    let literals = numeric_tokens(body).len().min(8);
    let branch =
        usize::from(body.contains("if ") || body.contains("when ") || body.contains("match "));
    let looping =
        usize::from(body.contains("for ") || body.contains("while ") || body.contains("loop "));
    matched
        .min(8)
        .saturating_add(literals)
        .saturating_add(branch)
        .saturating_add(looping)
}

fn compile_error_depth_bonus(
    task: &AgentTask,
    source: &str,
    reward: &crate::verify_pool_types::Reward,
) -> i32 {
    if task.language != crate::verify_pool_types::CodeLanguage::Rust
        || reward.passed
        || reward.diagnostics.is_empty()
    {
        return 0;
    }
    let bytes = source.as_bytes();
    let mut first_line = usize::MAX;
    for diag in &reward.diagnostics {
        let offset = usize::try_from(diag.start)
            .unwrap_or(bytes.len())
            .min(bytes.len());
        let line = 1_usize.saturating_add(bytes.get(..offset).map_or(0, |head| {
            head.iter().fold(0_usize, |acc, &byte| {
                acc.saturating_add(usize::from(byte == b'\n'))
            })
        }));
        if line < first_line {
            first_line = line;
        }
    }
    let count = i32::try_from(reward.diagnostics.len())
        .unwrap_or(0)
        .clamp(1, 8);
    let depth = if first_line == usize::MAX {
        0
    } else {
        i32::try_from(first_line).unwrap_or(0).clamp(1, 24)
    };
    depth
        .saturating_sub(1)
        .saturating_mul(6)
        .saturating_sub(count.saturating_mul(8))
}

pub fn candidate_dense_reward(
    task: &AgentTask,
    plan: &TaskPlan,
    source: &str,
    reward: &crate::verify_pool_types::Reward,
) -> i32 {
    let stub = crate::neuro_agent_filter::stub_source(task, plan, source);
    let compiled = reward.passed || reward.progress_milli >= 100;
    let shaped = crate::neuro_agent_rust_shaping::rust_shape(task, reward);
    let rust = task.language == crate::verify_pool_types::CodeLanguage::Rust;
    let syntax_clean = if rust {
        shaped.syntax_clean
    } else {
        reward.syntax_errors == 0
    };
    let typecheck_clean = if rust {
        shaped.typecheck_clean
    } else {
        compiled && syntax_clean && semantic_diagnostics_clean(reward)
    };
    let ratio = if reward.passed {
        1000
    } else if compiled {
        i32::try_from(
            i64::from(reward.progress_milli.saturating_sub(100))
                .saturating_mul(1000)
                .div_euclid(750)
                .clamp(0, 1000),
        )
        .unwrap_or(0)
    } else {
        0
    };
    let params_used = unused_param_count(task, source);
    let structure_hits = structure_feature_count(plan, source);
    let base = crate::grpo::granular_reward_milli(
        crate::grpo::RewardSignals {
            mode: if stub {
                crate::grpo::RewardMode::Stub
            } else {
                crate::grpo::RewardMode::Normal
            },
            syntax_clean,
            typecheck_clean,
            solved: reward.passed,
        },
        ratio,
        params_used,
        structure_hits,
    );
    let shaping = shaped
        .bonus
        .saturating_add(crate::neuro_agent_rust_shaping::closeness_penalty(reward))
        .saturating_add(crate::neuro_agent_rust_shaping::test_stage_bonus(reward))
        .saturating_add(crate::neuro_agent_rust_shaping::source_progress(reward))
        .saturating_add(crate::neuro_agent_rust_shaping::bplus_progress(
            task, source, reward,
        ));
    base.saturating_add(compile_error_depth_bonus(task, source, reward))
        .saturating_add(shaping)
}
