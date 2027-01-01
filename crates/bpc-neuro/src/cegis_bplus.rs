use crate::decoder_guard::parse_contract;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_cegis_expr::{Atom, Case, Expected};
use crate::neuro_agent_codegen_common::header_line;
use crate::neuro_agent_origin::{SourceOrigin, TaggedSource};
use crate::verify_pool_types::{CodeLanguage, Reward, VerifyDiagnostic};

const ROUNDS: usize = 3;
const MAX_NEIGHBORS: usize = 16;
const WORKERS: usize = 8;
const OP_PAIRS: [(&str, &str); 5] = [
    ("<=", "<"),
    (">=", ">"),
    ("==", "!="),
    ("<", "<="),
    (">", ">="),
];

fn better(lhs: &Reward, rhs: &Reward) -> bool {
    if lhs.passed != rhs.passed {
        return lhs.passed;
    }
    lhs.value_milli > rhs.value_milli
}

fn push_unique(out: &mut Vec<String>, candidate: String, source: &str) {
    let fresh = candidate != source && !out.iter().any(|item| item == &candidate);
    if fresh && out.len() < MAX_NEIGHBORS {
        out.push(candidate);
    }
}

fn numeric_neighbors(source: &str, out: &mut Vec<String>) {
    let bytes = source.as_bytes();
    let mut index = 0_usize;
    let mut in_string = false;
    while index < bytes.len() && out.len() < MAX_NEIGHBORS {
        let byte = bytes[index];
        if byte == b'"' {
            in_string = !in_string;
            index = index.saturating_add(1);
            continue;
        }
        if in_string {
            index = index.saturating_add(1);
            continue;
        }
        let prev = index.checked_sub(1).and_then(|slot| bytes.get(slot)).copied();
        let prev_ident = prev.is_some_and(|item| item.is_ascii_alphanumeric() || item == b'_');
        if byte.is_ascii_digit() && !prev_ident {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index = index.saturating_add(1);
            }
            let tail_ident = bytes
                .get(index)
                .is_some_and(|item| item.is_ascii_alphabetic() || *item == b'_');
            if tail_ident {
                continue;
            }
            let parsed = source
                .get(start..index)
                .and_then(|text| text.parse::<i64>().ok());
            if let Some(value) = parsed {
                for delta in [1_i64, -1_i64] {
                    let Some(next) = value.checked_add(delta) else {
                        continue;
                    };
                    if next < 0 {
                        continue;
                    }
                    let mut candidate = String::with_capacity(source.len().saturating_add(4));
                    candidate.push_str(source.get(..start).unwrap_or(""));
                    candidate.push_str(&next.to_string());
                    candidate.push_str(source.get(index..).unwrap_or(""));
                    push_unique(out, candidate, source);
                }
            }
            continue;
        }
        index = index.saturating_add(1);
    }
}

fn skip_operator(source: &str, at: usize, from: &str) -> bool {
    let tail = source.get(at.saturating_add(from.len())..).unwrap_or("");
    match from {
        "<" => tail.starts_with('=') || tail.starts_with('<'),
        ">" => tail.starts_with('=') || tail.starts_with('>'),
        "==" => {
            let head = source.get(..at).unwrap_or("");
            head.ends_with('!') || head.ends_with('=')
        }
        _ => false,
    }
}

fn operator_neighbors(source: &str, out: &mut Vec<String>) {
    for (from, to) in OP_PAIRS {
        let mut offset = 0_usize;
        while out.len() < MAX_NEIGHBORS {
            let found = source
                .get(offset..)
                .and_then(|rest| rest.find(from));
            let Some(found) = found else {
                break;
            };
            let at = offset.saturating_add(found);
            offset = at.saturating_add(from.len());
            if skip_operator(source, at, from) {
                continue;
            }
            let mut candidate = String::with_capacity(source.len().saturating_add(2));
            candidate.push_str(source.get(..at).unwrap_or(""));
            candidate.push_str(to);
            candidate.push_str(source.get(at.saturating_add(from.len())..).unwrap_or(""));
            push_unique(out, candidate, source);
        }
    }
}

fn best_index(checked: &[Reward]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (index, reward) in checked.iter().enumerate() {
        let current_better = best.is_none_or(|current| {
            checked
                .get(current)
                .is_none_or(|other| better(reward, other))
        });
        if current_better {
            best = Some(index);
        }
    }
    best
}

fn pick_next(
    pool: Vec<String>,
    verdicts: Vec<Reward>,
    current: &str,
    reward: &Reward,
) -> Option<(String, Reward)> {
    let mut chosen: Option<(String, Reward)> = None;
    for (source, verdict) in pool.into_iter().zip(verdicts) {
        if source == current {
            continue;
        }
        let accept = match chosen.as_ref() {
            Some((_, best_reward)) => better(&verdict, best_reward),
            None => better(&verdict, reward),
        };
        if accept {
            chosen = Some((source, verdict));
        }
    }
    chosen
}

fn matching_close(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0_i32;
    let mut index = open;
    while index < bytes.len() {
        match bytes[index] {
            b'(' => depth = depth.saturating_add(1),
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
        index = index.saturating_add(1);
    }
    None
}

fn push_assert_case(out: &mut Vec<Case>, inner: &str, params: usize) {
    let Some((lhs, rhs)) = inner.split_once("==") else {
        return;
    };
    let Some(open) = lhs.find('(') else {
        return;
    };
    let Some(close) = lhs.rfind(')') else {
        return;
    };
    let Some(args_raw) = lhs.get(open.saturating_add(1)..close) else {
        return;
    };
    let mut args = Vec::new();
    for part in args_raw.split(',') {
        let Ok(value) = part.trim().parse::<i64>() else {
            return;
        };
        args.push(Atom::Int(value));
    }
    if args.len() != params {
        return;
    }
    let Ok(target) = rhs.trim().parse::<i64>() else {
        return;
    };
    let case = Case {
        args,
        expected: Expected::Plain(Atom::Int(target)),
    };
    if !out.contains(&case) {
        out.push(case);
    }
}

fn assert_cases(diagnostics: &[VerifyDiagnostic], params: usize) -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    for diag in diagnostics {
        let message = diag.message.as_str();
        let mut offset = 0_usize;
        while let Some(found) = message
            .get(offset..)
            .and_then(|rest| rest.find("assert("))
        {
            let at = offset.saturating_add(found).saturating_add("assert".len());
            let Some(close) = matching_close(message, at) else {
                break;
            };
            if let Some(inner) = message.get(at.saturating_add(1)..close) {
                push_assert_case(&mut out, inner, params);
            }
            offset = close.saturating_add(1);
        }
    }
    out
}

fn pbe_sources(task: &AgentTask, diagnostics: &[VerifyDiagnostic]) -> Vec<String> {
    let contract = parse_contract(&task.signature);
    let params = contract.params.len();
    if params == 0 {
        return Vec::new();
    }
    let cases = assert_cases(diagnostics, params);
    if cases.is_empty() {
        return Vec::new();
    }
    let names: Vec<String> = contract
        .params
        .iter()
        .map(|(name, _)| name.clone())
        .collect();
    let header = header_line(task);
    let mut out: Vec<String> = Vec::new();
    for body in crate::neuro_agent_cegis_verify::candidate_bodies_multi(&cases, &names) {
        let source = format!("{header} {{\n    return {body}\n}}\n");
        if !out.contains(&source) {
            out.push(source);
        }
    }
    out
}

pub fn augment(task: &AgentTask, sources: &mut Vec<TaggedSource>, checked: &mut Vec<Reward>) -> usize {
    if task.language != CodeLanguage::BPlus || sources.is_empty() || sources.len() != checked.len() {
        return 0;
    }
    let Some(best) = best_index(checked) else {
        return 0;
    };
    if checked.get(best).is_some_and(|reward| reward.passed) {
        return 0;
    }
    let Some(seed_reward) = checked.get(best).cloned() else {
        return 0;
    };
    let mut current = sources
        .get(best)
        .map_or_else(String::new, |item| item.source.clone());
    let mut reward = seed_reward;
    let mut improved = false;
    for _round in 0..ROUNDS {
        let mut pool: Vec<String> = Vec::new();
        numeric_neighbors(&current, &mut pool);
        operator_neighbors(&current, &mut pool);
        if pool.is_empty() {
            break;
        }
        pool.push(current.clone());
        let verdicts = crate::iron_oracle::verify_task_batch(task, &pool, WORKERS);
        let Some((next_source, next_reward)) = pick_next(pool, verdicts, &current, &reward) else {
            break;
        };
        current = next_source;
        reward = next_reward;
        improved = true;
        if reward.passed {
            break;
        }
    }
    if !reward.passed {
        let diagnostics = checked
            .get(best)
            .map(|item| item.diagnostics.clone())
            .unwrap_or_default();
        let candidates = pbe_sources(task, &diagnostics);
        if !candidates.is_empty() {
            let verdicts = crate::iron_oracle::verify_task_batch(task, &candidates, WORKERS);
            if let Some((source, verdict)) = pick_next(candidates, verdicts, &current, &reward) {
                current = source;
                reward = verdict;
                improved = true;
            }
        }
    }
    if !improved || sources.iter().any(|item| item.source == current) {
        return 0;
    }
    sources.push(TaggedSource::new(current, SourceOrigin::Cegis));
    checked.push(reward);
    1
}
