use crate::decoder_guard::{delimiter_balance, parse_contract};
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_plan::TaskPlan;

#[path = "neuro_agent_filter_syntax.rs"] mod syntax;

pub const TOP_VERIFY: usize = 16;
const FALLBACK_VERIFY: usize = 4;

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
    if crate::neuro_agent_signature::struct_name(&task.signature).is_some() {
        return crate::neuro_agent_signature::matches(source, &task.signature);
    }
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
    if parsed.name != contract.name
        || parsed.return_type.trim() != contract.return_type.trim()
        || parsed.params.len() != contract.params.len()
    {
        return false;
    }
    let params_match = contract
        .params
        .iter()
        .zip(parsed.params.iter())
        .all(|((name, ty), (other, other_ty))| {
            other == name && other_ty.trim() == ty.trim()
        });
    if !params_match {
        return false;
    }
    contract
        .params
        .iter()
        .all(|(name, ty)| ty.trim() == "Global" || has_token(body, name))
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
    if let Some((callee, _)) = expression.split_once('(')
        && is_ident_char(callee.trim().chars().last().unwrap_or('\0'))
        && source.contains(&format!("fn {}(", callee.trim()))
    {
        return false;
    }
    (plan.requires.require_branch || plan.requires.require_loop)
        && !control
        && !trimmed.contains('<')
        && !trimmed.contains('>')
}

struct Candidate {
    contract: u8,
    delimiters: u8,
    fit: u8,
    semantic: u8,
    has_name: u8,
    cost: i64,
    len: usize,
    index: usize,
    source: String,
}

fn make_candidate(
    task: &AgentTask,
    plan: &TaskPlan,
    name: &str,
    index: usize,
    source: String,
) -> Candidate {
    let contract = u8::from(contract_ok(task, &source));
    let delimiters = u8::from(delimiter_ok(&source));
    let has_name = u8::from(if name.is_empty() {
        source.contains("fn ")
    } else {
        function_position(&source, name).is_some()
    });
    let fit = u8::from(plan_fit(plan, &source));
    let semantic =
        u8::from(crate::neuro_agent_semantic::semantic_check(plan, &source).is_empty());
    let cost = crate::neuro_agent_opt::estimate_cost(&source);
    let len = source.len();
    Candidate {
        contract,
        delimiters,
        fit,
        semantic,
        has_name,
        cost,
        len,
        index,
        source,
    }
}

fn push_unique(selected: &mut Vec<(usize, String)>, candidate: &Candidate) {
    if selected
        .iter()
        .any(|existing| existing.1 == candidate.source)
    {
        return;
    }
    selected.push((candidate.index, candidate.source.clone()));
}

pub fn select_top(
    task: &AgentTask,
    plan: &TaskPlan,
    sources: Vec<String>,
    limit: usize,
) -> Vec<String> {
    let contract = parse_contract(&task.signature);
    let complex = crate::neuro_agent_signature::has_complex_contract(&task.signature);
    let candidates: Vec<Candidate> = sources
        .into_iter()
        .enumerate()
        .filter(|(_, source)| {
            !source.trim().is_empty() && syntax::candidate_syntax_ok(task.language, source)
        })
        .map(|(index, source)| make_candidate(task, plan, &contract.name, index, source))
        .collect();
    let mut preferred: Vec<&Candidate> = candidates
        .iter()
        .filter(|item| {
            item.contract != 0
                && item.delimiters != 0
                && !trivial_stub(plan, &contract.name, &item.source)
        })
        .collect();
    preferred.sort_by(|left, right| {
        right
            .fit
            .cmp(&left.fit)
            .then_with(|| right.semantic.cmp(&left.semantic))
            .then_with(|| left.cost.cmp(&right.cost))
            .then_with(|| left.len.cmp(&right.len))
            .then_with(|| left.index.cmp(&right.index))
    });
    let mut selected: Vec<(usize, String)> = Vec::new();
    for item in preferred {
        push_unique(&mut selected, item);
        if selected.len() >= limit {
            break;
        }
    }
    if selected.is_empty() {
        let mut rescue: Vec<&Candidate> = candidates
            .iter()
            .filter(|item| complex || item.delimiters != 0)
            .collect();
        rescue.sort_by(|left, right| {
            right
                .has_name
                .cmp(&left.has_name)
                .then_with(|| right.delimiters.cmp(&left.delimiters))
                .then_with(|| right.contract.cmp(&left.contract))
                .then_with(|| right.fit.cmp(&left.fit))
                .then_with(|| right.semantic.cmp(&left.semantic))
                .then_with(|| left.cost.cmp(&right.cost))
                .then_with(|| left.len.cmp(&right.len))
                .then_with(|| left.index.cmp(&right.index))
        });
        let cap = limit.clamp(1, FALLBACK_VERIFY);
        for item in rescue {
            push_unique(&mut selected, item);
            if selected.len() >= cap {
                break;
            }
        }
    }
    selected.sort_by_key(|item| item.0);
    selected.into_iter().map(|item| item.1).collect()
}

#[cfg(test)]
#[path = "neuro_agent_filter_tests.rs"]
mod tests;
