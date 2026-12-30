use crate::decoder_guard::{delimiter_balance, parse_contract};
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_plan::TaskPlan;

pub const TOP_VERIFY: usize = 16;

fn delimiter_ok(source: &str) -> bool {
    delimiter_balance(source) == Some(0)
}

fn plan_fit(plan: &TaskPlan, source: &str) -> bool {
    if plan.requires.require_branch
        && !["if ", "match ", "when "].iter().any(|item| source.contains(item))
    {
        return false;
    }
    if plan.requires.require_loop
        && !["while ", "for "].iter().any(|item| source.contains(item))
    {
        return false;
    }
    plan.constants.iter().all(|constant| {
        let name = constant.split('=').next().unwrap_or("").trim();
        name.is_empty() || source.contains(name)
    })
}

fn contract_ok(task: &AgentTask, source: &str) -> bool {
    let contract = parse_contract(&task.signature);
    if contract.name.is_empty() {
        return false;
    }
    let marker = format!("fn {}", contract.name);
    let Some(position) = source.find(&marker) else {
        return false;
    };
    let after = position
        .saturating_add(marker.len())
        .min(source.len());
    let tail = source.get(after..).unwrap_or("");
    if !tail.chars().next().is_some_and(|ch| ch == '(' || ch.is_whitespace()) {
        return false;
    }
    let Some(open) = source.get(position..).and_then(|rest| rest.find('{')) else {
        return false;
    };
    let open = position.saturating_add(open);
    let header = source.get(position..open).unwrap_or("");
    let parsed = parse_contract(header);
    if parsed.return_type.trim() != contract.return_type.trim() {
        return false;
    }
    let params_match = contract.params.iter().all(|(name, ty)| {
        parsed
            .params
            .iter()
            .any(|(other, other_ty)| other == name && other_ty.trim() == ty.trim())
    });
    if !params_match {
        return false;
    }
    let Some(close) = source.rfind('}') else {
        return false;
    };
    if close <= open {
        return false;
    }
    let body = source.get(open.saturating_add(1)..close).unwrap_or("");
    contract
        .params
        .iter()
        .all(|(name, _)| body.matches(name.as_str()).count() > 0)
}

pub fn select_top(
    task: &AgentTask,
    plan: &TaskPlan,
    sources: Vec<String>,
    limit: usize,
) -> Vec<String> {
    let mut scored: Vec<(bool, bool, bool, bool, i64, usize, usize, String)> = sources
        .into_iter()
        .enumerate()
        .filter(|(_, source)| !source.trim().is_empty())
        .map(|(index, source)| {
            let contract = contract_ok(task, &source);
            let delimiters = delimiter_ok(&source);
            let fit = plan_fit(plan, &source);
            let semantic = crate::neuro_agent_semantic::semantic_check(plan, &source).is_empty();
            let cost = crate::neuro_agent_opt::estimate_cost(&source);
            (contract, delimiters, fit, semantic, cost, source.len(), index, source)
        })
        .collect();
    scored.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| right.1.cmp(&left.1))
            .then_with(|| right.2.cmp(&left.2))
            .then_with(|| right.3.cmp(&left.3))
            .then_with(|| left.4.cmp(&right.4))
            .then_with(|| left.5.cmp(&right.5))
            .then_with(|| left.6.cmp(&right.6))
    });
    let mut selected: Vec<(usize, String)> = Vec::with_capacity(limit.min(scored.len()));
    for item in scored {
        if selected.iter().any(|existing| existing.1 == item.7) {
            continue;
        }
        selected.push((item.6, item.7));
        if selected.len() >= limit {
            break;
        }
    }
    selected.sort_by_key(|item| item.0);
    selected.into_iter().map(|item| item.1).collect()
}

#[cfg(test)]
mod tests {
    use super::{contract_ok, delimiter_ok, select_top, TOP_VERIFY};
    use crate::neuro_agent::AgentTask;
    use crate::neuro_agent_plan::plan_task;
    use crate::verify_pool_types::CodeLanguage;

    #[test]
    fn rejects_wrong_name_return_or_unused_params() {
        let task = AgentTask::new(
            CodeLanguage::Rust,
            "src/pick.rs",
            "pub fn pick(a: i64, b: i64) -> i64",
        )
        .with_spec("Pick one input.");
        let good = "pub fn pick(a: i64, b: i64) -> i64 {\n    return a + b\n}\n";
        assert!(contract_ok(&task, good));
        assert!(delimiter_ok(good));
        assert!(!contract_ok(
            &task,
            "pub fn other(a: i64, b: i64) -> i64 {\n    return a + b\n}\n"
        ));
        assert!(!contract_ok(
            &task,
            "pub fn pick(a: i64, b: i64) -> i32 {\n    return a + b\n}\n"
        ));
        assert!(!contract_ok(
            &task,
            "pub fn pick(a: i64, b: i64) -> i64 {\n    return a\n}\n"
        ));
        assert!(!delimiter_ok("pub fn pick(a: i64) -> i64 {\n    return a\n"));
    }

    #[test]
    fn selects_top_sixteen_by_static_key() {
        let task = AgentTask::new(
            CodeLanguage::Rust,
            "src/pick.rs",
            "pub fn pick(a: i64, b: i64) -> i64",
        )
        .with_spec("Pick one input.");
        let plan = plan_task(&task, "");
        let mut sources = Vec::new();
        for index in 0..24 {
            sources.push(format!(
                "pub fn pick(a: i64, b: i64) -> i64 {{\n    let bias = {index};\n    return a + b + bias\n}}\n"
            ));
        }
        let filtered = select_top(&task, &plan, sources, TOP_VERIFY);
        assert_eq!(filtered.len(), TOP_VERIFY);
        assert!(contract_ok(&task, &filtered[0]));
    }
}
