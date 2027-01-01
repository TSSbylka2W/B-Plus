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
    let body = source.find('{').map_or("", |index| source.get(index..).unwrap_or(""));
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
    let body = source.find('{').map_or("", |index| source.get(index..).unwrap_or(""));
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
    let branch = usize::from(body.contains("if ") || body.contains("when ") || body.contains("match "));
    let looping = usize::from(body.contains("for ") || body.contains("while ") || body.contains("loop "));
    matched.min(8).saturating_add(literals).saturating_add(branch).saturating_add(looping)
}

pub(super) fn candidate_dense_reward(
    task: &AgentTask,
    plan: &TaskPlan,
    source: &str,
    reward: &crate::verify_pool_types::Reward,
) -> i32 {
    let stub = crate::neuro_agent_filter::stub_source(task, plan, source);
    let compiled = reward.passed || reward.progress_milli >= 100;
    let syntax_clean = reward.syntax_errors == 0;
    let typecheck_clean = compiled && syntax_clean && semantic_diagnostics_clean(reward);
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
    crate::grpo::granular_reward_milli(
        stub,
        syntax_clean,
        typecheck_clean,
        reward.passed,
        ratio,
        params_used,
        structure_hits,
    )
}
