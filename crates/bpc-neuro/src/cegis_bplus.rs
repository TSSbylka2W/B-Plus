use crate::cegis_bplus_asserts::assert_cases;
use crate::cegis_bplus_mutate::{numeric_neighbors, operator_neighbors};
use crate::decoder_guard::parse_contract;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen_common::header_line;
use crate::neuro_agent_origin::{SourceOrigin, TaggedSource};
use crate::verify_pool_types::{CodeLanguage, Reward, VerifyDiagnostic};

const ROUNDS: usize = 3;
const WORKERS: usize = 8;

fn better(lhs: &Reward, rhs: &Reward) -> bool {
    if lhs.passed != rhs.passed {
        return lhs.passed;
    }
    lhs.value_milli > rhs.value_milli
}

pub fn best_index(checked: &[Reward]) -> Option<usize> {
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

pub fn pick_next(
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

fn pbe_sources(task: &AgentTask, diagnostics: &[VerifyDiagnostic]) -> Vec<String> {
    let contract = parse_contract(&task.signature);
    let params = contract.params.len();
    if params == 0 {
        return Vec::new();
    }
    let mut cases = assert_cases(diagnostics, params);
    if let Some(tests) = task.test.as_deref() {
        for case in crate::cegis_bplus_asserts::assert_cases_from_text(tests, params) {
            if !cases.contains(&case) {
                cases.push(case);
            }
        }
    }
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
    for body in crate::neuro_agent_cegis_verify::candidate_bodies_multi(&cases, &names, "otherwise")
    {
        let source = format!("{header} {{\n    return {body}\n}}\n");
        if !out.contains(&source) {
            out.push(source);
        }
    }
    out
}

pub fn expand_group(task: &AgentTask, source: &str, limit: usize) -> Vec<String> {
    if task.language != CodeLanguage::BPlus || source.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut pool = Vec::new();
    numeric_neighbors(source, &mut pool);
    operator_neighbors(source, &mut pool);
    if pool.len() < limit {
        let contract = parse_contract(&task.signature);
        let names: Vec<String> = contract
            .params
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        crate::cegis_bplus_mutate::bplus_fallback_neighbors(source, &names, &mut pool);
    }
    pool.truncate(limit);
    pool
}

pub fn augment(
    task: &AgentTask,
    sources: &mut Vec<TaggedSource>,
    checked: &mut Vec<Reward>,
) -> usize {
    if task.language != CodeLanguage::BPlus || sources.is_empty() || sources.len() != checked.len()
    {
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
            .map_or_default(|item| item.diagnostics.clone());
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

#[cfg(test)]
mod tests {
    use super::pbe_sources;
    use crate::neuro_agent::{AgentTask, QualityPolicy};
    use crate::verify_pool_types::{CodeLanguage, VerifyDiagnostic};

    #[test]
    fn synthesizes_neg_from_bplus_asserts() {
        let tests = "test \"bplus_neg\" {\n    assert(bplus_neg_ab(4) == -4)\n    assert(bplus_neg_ab(0) == 0)\n    assert(bplus_neg_ab(-2) == 2)\n}";
        let task = AgentTask::new(
            CodeLanguage::BPlus,
            "src/pb_neg.bplus",
            "fn bplus_neg_ab(x: i64) -> i64",
        )
        .with_spec("Return the arithmetic negation of x.")
        .with_test(tests)
        .with_quality(QualityPolicy::no_alloc());
        let message = "bplus test `bplus_neg` failed: runtime error: assertion failed; left: 4 right: -4 (0/1 passed); asserts: assert(bplus_neg_ab(4) == -4); assert(bplus_neg_ab(0) == 0); assert(bplus_neg_ab(-2) == 2)";
        let diagnostic = VerifyDiagnostic {
            code: "E-ORACLE-TEST".to_owned(),
            message: message.to_owned(),
            start: 0,
            end: 1,
            penalty_milli: -4000,
            syntax: false,
            progress_milli: 0,
        };
        let sources = pbe_sources(&task, &[diagnostic]);
        assert_ne!(sources, [] as [String; 0]);
        let verdicts = crate::iron_oracle::verify_task_batch(&task, &sources, 2);
        assert!(verdicts.first().is_some_and(|item| item.passed));
    }
}
