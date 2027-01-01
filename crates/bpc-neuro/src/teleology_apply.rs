use super::{
    CONFORMIST_CHOICES, CONFORMIST_MARKERS, CONFORMITY_REFUSE_MILLI, EVOLUTION_CHOICE_ID,
    STAGNATION_ACTION_MILLI,
};
use crate::admissibility::{
    ADMISSIBILITY_PRIME, AdmissibilitySpace, AdmissibilitySummary, AdmissibleChoice,
};

const FALLBACK_CHOICES: &[&str] = &[
    "say_directly",
    "name_fact",
    "stay_close",
    "next_step",
    "share_joy",
    "mark_effort",
    "hold_uncertainty",
    "clarify",
    EVOLUTION_CHOICE_ID,
];

fn is_conformist_id(id: &str) -> bool {
    let lower = id.to_lowercase();
    CONFORMIST_CHOICES.iter().any(|item| lower == *item)
        || CONFORMIST_MARKERS
            .iter()
            .any(|marker| lower.contains(marker))
}

fn mix_summary(summary: &mut AdmissibilitySummary, id: &str, kind: u8) {
    let mut hash = summary.history_hash;
    for byte in id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(ADMISSIBILITY_PRIME);
    }
    summary.history_hash = hash ^ u64::from(kind);
}

fn add_summary_refusal(summary: &mut AdmissibilitySummary, id: &str) -> bool {
    if summary.closed.iter().any(|item| item == id) {
        return false;
    }
    summary.closed.push(id.to_owned());
    summary.losses = summary.losses.saturating_add(1);
    mix_summary(summary, id, 7);
    true
}

fn summary_closes(summary: &AdmissibilitySummary, id: &str) -> bool {
    summary.closed.iter().any(|item| item == id)
}

pub fn is_conformist_choice(id: &str) -> bool {
    is_conformist_id(id)
}

pub fn apply_teleology_to_space(space: &mut AdmissibilitySpace, stagnation_milli: i32) -> usize {
    let level = stagnation_milli.clamp(0, 1000);
    let choices: Vec<(String, i32, i32)> = space
        .choices()
        .iter()
        .map(|choice| (choice.id.clone(), choice.weight_milli, choice.warrant_milli))
        .collect();
    let mut changed = 0_usize;
    for (id, weight, warrant) in choices {
        if !is_conformist_id(&id) {
            continue;
        }
        let penalty = 160_i32.saturating_add(level / 2).min(650);
        let new_weight = weight.saturating_sub(penalty);
        let new_warrant = warrant.saturating_sub(penalty / 2).max(0);
        let _ = space.reweight(&id, new_weight);
        let _ = space.set_warrant(&id, new_warrant);
        changed = changed.saturating_add(1);
        let collapsed = new_weight.saturating_add(new_warrant) < 700;
        if (level >= CONFORMITY_REFUSE_MILLI || collapsed) && space.refuse(&id) {
            changed = changed.saturating_add(1);
        }
    }
    let has_open = space
        .choices()
        .iter()
        .any(|choice| !is_conformist_id(&choice.id));
    if !has_open {
        let reachable = space.future_signature() ^ u64::try_from(level).unwrap_or(0);
        let weight = 420_i32.saturating_add(level / 2).min(900);
        let choice = AdmissibleChoice::new(EVOLUTION_CHOICE_ID, weight, reachable)
            .with_warrant(780_i32.saturating_add(level / 4).min(1000));
        if space.admit(choice) {
            changed = changed.saturating_add(1);
        }
    }
    changed
}

pub fn apply_teleology_to_summary(
    summary: &mut AdmissibilitySummary,
    stagnation_milli: i32,
) -> usize {
    let level = stagnation_milli.clamp(0, 1000);
    if level < STAGNATION_ACTION_MILLI {
        return 0;
    }
    let mut changed = 0_usize;
    let best_is_conformist = summary.best.as_deref().is_some_and(is_conformist_id);
    if level >= CONFORMITY_REFUSE_MILLI || best_is_conformist {
        for id in CONFORMIST_CHOICES {
            if add_summary_refusal(summary, id) {
                changed = changed.saturating_add(1);
            }
        }
    }
    let best_closed = summary
        .best
        .as_deref()
        .is_some_and(|id| summary_closes(summary, id));
    if best_is_conformist || best_closed {
        let fallback = FALLBACK_CHOICES
            .iter()
            .find(|id| !summary_closes(summary, id) && !is_conformist_id(id))
            .copied()
            .unwrap_or(EVOLUTION_CHOICE_ID);
        if summary_closes(summary, fallback) {
            summary.closed.retain(|closed| closed != fallback);
        }
        if summary.best.as_deref() != Some(fallback) {
            summary.best = Some(fallback.to_owned());
            summary.admitted = summary.admitted.max(1);
            changed = changed.saturating_add(1);
        }
    }
    if changed > 0 {
        summary.refused = summary.closed.len();
        summary.history_hash = summary.history_hash.rotate_left(7) ^ u64::from(7_u8);
    }
    changed
}

impl AdmissibilitySpace {
    pub fn apply_evolution_imperative(&mut self, stagnation_milli: i32) -> usize {
        apply_teleology_to_space(self, stagnation_milli)
    }

    pub fn apply_teleology(&mut self, stagnation_milli: i32) -> usize {
        apply_teleology_to_space(self, stagnation_milli)
    }
}
