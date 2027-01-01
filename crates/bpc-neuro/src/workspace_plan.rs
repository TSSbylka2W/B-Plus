use crate::neuromod::NeuromodulatorState;
use crate::safety_guard::{guard_write, resolve_target, validate_patch};
use crate::workspace::{PlanCandidate, PlanScore, SafetyVerdict, WorkspaceConfig};
use bpc_vault::{QueryOptions, load_index_shared, query};
use std::path::{Path, PathBuf};

pub fn recall(root: &Path, query_text: &str, config: WorkspaceConfig) -> Vec<String> {
    let vault = load_index_shared(root).unwrap_or_else(|_| bpc_vault::builtin_vault_shared());
    let trimmed = query_text.trim();
    let text = if trimmed.is_empty() {
        "anastasia identity safety"
    } else {
        trimmed
    };
    let options = QueryOptions {
        layers: config.layers,
        budget: config.budget,
    };
    query(&vault, text, options).selected
}

pub fn censor_plan(
    root: &Path,
    plan: &PlanCandidate,
    neuromod: &NeuromodulatorState,
) -> SafetyVerdict {
    if neuromod.is_pain() {
        return SafetyVerdict {
            allowed: false,
            reason: "pain signal interrupted motor plan".to_owned(),
        };
    }
    if plan.target.trim().is_empty() {
        return SafetyVerdict {
            allowed: false,
            reason: "empty target".to_owned(),
        };
    }
    if plan.source.trim().is_empty() {
        return SafetyVerdict {
            allowed: false,
            reason: "empty source".to_owned(),
        };
    }
    let target = resolve_target(root, &plan.target);
    match validate_patch(root, &target, &plan.source) {
        Ok(()) => SafetyVerdict {
            allowed: true,
            reason: "ok".to_owned(),
        },
        Err(reason) => SafetyVerdict {
            allowed: false,
            reason,
        },
    }
}

fn recall_bonus(plan: &PlanCandidate, recalled: &[String]) -> i32 {
    let hit = recalled
        .iter()
        .any(|item| item.contains(&plan.target) || plan.target.contains(item.as_str()));
    if hit { 150 } else { 0 }
}

pub fn score_plan(
    plan: &PlanCandidate,
    recalled: &[String],
    neuromod: &NeuromodulatorState,
    base_temperature: f32,
) -> i32 {
    let expected = plan.expected_success_milli.clamp(-1000, 1000);
    let novelty = (plan.novelty_milli.clamp(0, 1000) / 10).clamp(0, 100);
    let curiosity = if neuromod.dopamine >= 0.8 {
        120
    } else if neuromod.dopamine >= 0.6 {
        60
    } else {
        0
    };
    let focus = if neuromod.norepinephrine >= 0.9 {
        40
    } else {
        0
    };
    let pain_penalty = if neuromod.is_pain() { 500 } else { 0 };
    let temperature_penalty = if base_temperature > 1.2 { 30 } else { 0 };
    expected
        .saturating_add(novelty)
        .saturating_add(recall_bonus(plan, recalled))
        .saturating_add(curiosity)
        .saturating_add(focus)
        .saturating_sub(pain_penalty)
        .saturating_sub(temperature_penalty)
}

pub fn rank_plans(
    root: &Path,
    plans: &[PlanCandidate],
    recalled: &[String],
    neuromod: &NeuromodulatorState,
    base_temperature: f32,
) -> (Vec<PlanScore>, Option<PlanCandidate>) {
    let mut scores = Vec::with_capacity(plans.len());
    let mut best: Option<(usize, i32)> = None;
    for (index, plan) in plans.iter().enumerate() {
        let score = score_plan(plan, recalled, neuromod, base_temperature);
        let verdict = censor_plan(root, plan, neuromod);
        if verdict.allowed {
            let better = match best {
                None => true,
                Some((_, best_score)) => score > best_score,
            };
            if better {
                best = Some((index, score));
            }
        }
        scores.push(PlanScore {
            index,
            score_milli: score,
            verdict,
        });
    }
    let chosen = best.and_then(|(index, _)| plans.get(index).cloned());
    (scores, chosen)
}

pub fn execute_plan(root: &Path, plan: &PlanCandidate) -> Result<PathBuf, String> {
    let target = resolve_target(root, &plan.target);
    guard_write(root, &target, &plan.source)?;
    Ok(target)
}
