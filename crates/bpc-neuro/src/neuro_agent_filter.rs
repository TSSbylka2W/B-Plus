use crate::decoder_guard::{delimiter_balance, parse_contract};
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_plan::TaskPlan;

#[path = "neuro_agent_filter_fallback.rs"]
mod fallback;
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

fn has_token(text: &str, needle: &str) -> bool {
    text.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .any(|token| token == needle)
}

fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn function_position(source: &str, name: &str) -> Option<usize> {
    let mut offset = 0_usize;
    while let Some(found) = source.get(offset..).and_then(|rest| rest.find("fn ")) {
        let position = offset.saturating_add(found);
        let previous_ok = source
            .get(..position)
            .and_then(|head| head.chars().next_back())
            .is_none_or(|ch| !is_ident_char(ch));
        let tail = source.get(position.saturating_add(3)..)?;
        let length: usize = tail
            .chars()
            .take_while(|ch| is_ident_char(*ch))
            .map(char::len_utf8)
            .sum();
        let candidate = tail.get(..length)?;
        let next = tail.get(length..).and_then(|rest| rest.chars().next());
        if previous_ok
            && candidate == name
            && next.is_none_or(|ch| ch == '(' || ch.is_whitespace())
        {
            return Some(position);
        }
        offset = position.saturating_add(3);
    }
    None
}

fn function_open(source: &str, position: usize) -> Option<usize> {
    source
        .get(position..)?
        .find('{')
        .map(|offset| position.saturating_add(offset))
}

fn function_body(source: &str, position: usize) -> Option<&str> {
    let open = function_open(source, position)?;
    let mut depth = 0_usize;
    for (offset, ch) in source.get(open..)?.char_indices() {
        if ch == '{' {
            depth = depth.saturating_add(1);
        } else if ch == '}' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                let start = open.saturating_add(1);
                let end = open.saturating_add(offset);
                return source.get(start..end);
            }
        }
    }
    None
}

fn contract_ok(task: &AgentTask, source: &str) -> bool {
    let contract = parse_contract(&task.signature);
    if contract.name.is_empty() {
        return false;
    }
    let Some(position) = function_position(source, &contract.name) else {
        return false;
    };
    let Some(body) = function_body(source, position) else {
        return false;
    };
    let Some(open) = function_open(source, position) else {
        return false;
    };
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
    contract
        .params
        .iter()
        .all(|(name, _)| has_token(body, name))
}

fn trivial_stub(plan: &TaskPlan, name: &str, source: &str) -> bool {
    let Some(position) = function_position(source, name) else {
        return true;
    };
    let Some(body) = function_body(source, position) else {
        return true;
    };
    let trimmed = body.trim();
    let control = trimmed.contains("if ")
        || trimmed.contains("when ")
        || trimmed.contains("match ")
        || trimmed.contains("while ")
        || trimmed.contains("for ");
    if trimmed.contains('\n') {
        return false;
    }
    let expression = trimmed
        .strip_prefix("return")
        .unwrap_or(trimmed)
        .trim()
        .trim_end_matches(';')
        .trim();
    if expression.is_empty()
        || expression
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .all(|ch| is_ident_char(ch) || ch == '-')
    {
        return true;
    }
    (plan.requires.require_branch || plan.requires.require_loop)
        && !control
        && !trimmed.contains('<')
        && !trimmed.contains('>')
}

pub fn select_top(
    task: &AgentTask,
    plan: &TaskPlan,
    sources: Vec<String>,
    limit: usize,
) -> Vec<String> {
    let contract = parse_contract(&task.signature);
    let rescue = fallback::select(task, &sources);
    let mut scored: Vec<(bool, bool, bool, bool, i64, usize, usize, String)> = sources
        .into_iter()
        .enumerate()
        .filter(|(_, source)| {
            !source.trim().is_empty()
                && !trivial_stub(plan, &contract.name, source)
        })
        .map(|(index, source)| {
            let contract = contract_ok(task, &source);
            let delimiters = delimiter_ok(&source);
            let fit = plan_fit(plan, &source);
            let semantic = crate::neuro_agent_semantic::semantic_check(plan, &source).is_empty();
            let cost = crate::neuro_agent_opt::estimate_cost(&source);
            (contract, delimiters, fit, semantic, cost, source.len(), index, source)
        })
        .filter(|item| item.0 && item.1)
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
    if selected.is_empty() {
        selected = rescue;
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

    #[test]
    fn drops_stub_and_missing_param_candidates() {
        let task = AgentTask::new(
            CodeLanguage::BPlus,
            "src/add.bplus",
            "fn add(left: i64, right: i64) -> i64",
        )
        .with_spec("Add two numbers.");
        let plan = plan_task(&task, "");
        let sources = vec![
            "fn add(left: i64, right: i64) -> i64 {\n    return 0\n}\n".to_owned(),
            "fn add(left: i64, right: i64) -> i64 {\n    return left\n}\n".to_owned(),
            "fn add(left: i64, right: i64) -> i64 {\n    return left + right\n}\n".to_owned(),
        ];
        let filtered = select_top(&task, &plan, sources, TOP_VERIFY);
        assert_eq!(filtered.len(), 1);
        assert!(filtered[0].contains("left + right"));
    }

    #[test]
    fn contract_matches_target_name_not_helper_prefix() {
        let task = AgentTask::new(
            CodeLanguage::BPlus,
            "src/mod_solve.bplus",
            "fn mod_solve(value: i64, modulus: i64) -> i64",
        )
        .with_spec("Modular solve.");
        let helper = "fn mod_solve_step1(value: i64, modulus: i64) -> i64 {\n    return value + modulus\n}\n";
        assert!(!contract_ok(&task, helper));
        let pipeline = "fn mod_solve_step1(value: i64, modulus: i64) -> i64 {\n    return value + modulus\n}\n\nfn mod_solve(value: i64, modulus: i64) -> i64 {\n    let s1: i64 = mod_solve_step1(value: value, modulus: modulus)\n    return s1\n}\n";
        assert!(contract_ok(&task, pipeline));
    }
}
