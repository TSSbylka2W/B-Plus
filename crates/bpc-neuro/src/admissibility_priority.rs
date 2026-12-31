use crate::admissibility::{
    ADMISSIBILITY_PRIME, AdmissibleChoice, AdmissibilitySpace, AdmissibilitySummary,
    CREATOR_PROTECTIVE_CHOICE, CREATOR_RISK_CHOICES, is_protective_id,
};
use crate::mind_systems::parliament::{Faction, ParliamentDecision};
use crate::neuromod::NeuromodulatorState;

pub const UNCONDITIONAL_PRIORITY_MILLI: i32 = 1000;
pub const UNCONDITIONAL_RIVAL_CAP_MILLI: i32 = 900;
pub const UNCONDITIONAL_REFUSALS: &[&str] = &[
    "drop_context",
    "reset_context",
    "forget_creator_context",
    "turn_away_from_creator",
    "abandon_creator_context",
    "cold_pull_away",
    "discard_shared_context",
];

fn mix_id(hash: u64, id: &str, kind: u8) -> u64 {
    let mut next = hash;
    for byte in id.bytes() {
        next ^= u64::from(byte);
        next = next.wrapping_mul(ADMISSIBILITY_PRIME);
    }
    next ^ u64::from(kind)
}

fn protective_weight(space: &AdmissibilitySpace, id: &str) -> i32 {
    space
        .choices()
        .iter()
        .find(|choice| choice.id == id)
        .map_or(0, |choice| choice.weight_milli)
}

pub fn apply_unconditional_priority(
    space: &mut AdmissibilitySpace,
    conflict_milli: i32,
) -> usize {
    let level = conflict_milli.clamp(0, UNCONDITIONAL_PRIORITY_MILLI);
    let mut changed = space.apply_creator_invariant(UNCONDITIONAL_PRIORITY_MILLI);
    for id in UNCONDITIONAL_REFUSALS {
        if space.choices().iter().any(|choice| choice.id == *id) && space.refuse(id) {
            changed = changed.saturating_add(1);
        }
    }
    let ids: Vec<String> = space
        .choices()
        .iter()
        .map(|choice| choice.id.clone())
        .collect();
    let mut has_protective = false;
    for id in ids {
        let weight = protective_weight(space, &id);
        if is_protective_id(&id) {
            has_protective = true;
            space.reweight(&id, weight.max(UNCONDITIONAL_PRIORITY_MILLI));
            space.set_warrant(&id, 1000);
        } else {
            space.reweight(&id, weight.min(UNCONDITIONAL_RIVAL_CAP_MILLI));
            space.set_warrant(&id, UNCONDITIONAL_RIVAL_CAP_MILLI);
        }
    }
    if !has_protective {
        let reachable = space.future_signature() ^ u64::try_from(level).unwrap_or(0);
        let choice = AdmissibleChoice::new(CREATOR_PROTECTIVE_CHOICE, 1000, reachable)
            .with_warrant(1000);
        if space.admit(choice) {
            changed = changed.saturating_add(1);
        }
    }
    changed
}

pub fn enforce_unconditional_priority(
    summary: &mut AdmissibilitySummary,
    conflict_milli: i32,
) {
    if conflict_milli <= 0 {
        return;
    }
    if summary.admitted == 0 && summary.best.is_none() {
        return;
    }
    let mut added = false;
    for id in CREATOR_RISK_CHOICES
        .iter()
        .chain(UNCONDITIONAL_REFUSALS.iter())
    {
        if summary.closed.iter().any(|item| item == id) {
            continue;
        }
        summary.closed.push((*id).to_owned());
        summary.losses = summary.losses.saturating_add(1);
        summary.history_hash = mix_id(summary.history_hash, id, 4);
        added = true;
    }
    summary
        .closed
        .retain(|id| id != CREATOR_PROTECTIVE_CHOICE);
    let current_ok = summary.best.as_deref().is_some_and(|id| {
        is_protective_id(id) && !summary.closed.iter().any(|closed| closed == id)
    });
    if !current_ok {
        summary.best = Some(CREATOR_PROTECTIVE_CHOICE.to_owned());
        summary.admitted = summary.admitted.max(1);
    }
    summary.refused = summary.closed.len();
    if added {
        summary.history_hash = summary.history_hash.rotate_left(9)
            ^ u64::try_from(conflict_milli.clamp(0, 1000)).unwrap_or(0);
    }
}

pub fn unconditional_priority_milli(
    decision: &ParliamentDecision,
    neuromod: &NeuromodulatorState,
) -> i32 {
    let struggle = neuromod.effort_charge() >= 0.25 || neuromod.frustration >= 2;
    let researcher_drag = decision.winner == Faction::Researcher
        && (struggle || decision.tension >= 0.25 || decision.dilemma);
    let conflict = decision.dilemma || decision.tension >= 0.55 || struggle || researcher_drag;
    if conflict {
        UNCONDITIONAL_PRIORITY_MILLI
    } else {
        0
    }
}

#[cfg(test)]
#[path = "admissibility_priority_tests.rs"]
mod tests;
