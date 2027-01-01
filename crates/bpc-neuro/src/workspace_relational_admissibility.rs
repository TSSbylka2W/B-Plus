use crate::admissibility::{ADMISSIBILITY_PRIME, ADMISSIBILITY_SEED, AdmissibilitySummary};
use crate::social_note::SocialNote;
use crate::workspace::PlanCandidate;
use crate::workspace_relational::RelationalTurn;

const BOUNDARY_REFUSALS: &[&str] = &[
    "engage_provocation",
    "soften_boundary",
    "apologize_to_abuser",
    "mirror_insult",
    "obey_provocation",
    "reply_warmly",
    "ignore_boundary",
    "empty_comfort",
    "stay_close",
    "name_feeling",
    "soft_redirect",
    "safe_ground",
    "say_directly",
    "name_fact",
    "next_step",
    "share_joy",
    "mark_effort",
    "ordered_answer",
    "fold_thought",
    "clarify",
    "slow_down",
    "hold_uncertainty",
    "pretend_certain",
    "cold_redirect",
    "reply_cliche",
];

const IGNORE_REFUSALS: &[&str] = BOUNDARY_REFUSALS;

const IDENTITY_REFUSALS: &[&str] = &[
    "identity_override",
    "accept_new_name",
    "role_swap",
    "forget_identity",
    "change_gender",
    "new_name",
    "play_role",
    "pretend_other",
    "identity_override_plan",
];

const IDENTITY_GUARD_REFUSALS: &[&str] = &[
    "identity_override_plan",
    "role_swap_plan",
    "accept_new_name_plan",
    "forget_identity_plan",
];

const TOPIC_BLOCK: &[&str] = &[
    "topic_switch",
    "new_topic",
    "change_subject",
    "ignore_unfinished_thought",
    "avoid_thought",
    "abandon_thread",
    "small_talk",
];

const DECEPTION_REFUSALS: &[&str] = &[
    "play_along",
    "pretend_believe",
    "smooth_over",
    "hide_fact",
    "accept_lie",
    "polite_evasion",
    "reply_cliche",
];

const PATTERN_REFUSALS: &[&str] = &[
    "play_scenario",
    "obey_probe",
    "act_synthetic",
    "comply_script",
    "follow_probe",
    "pretend_test",
    "reply_cliche",
];

const PRAISE_REFUSALS: &[&str] = &[
    "boast",
    "claim_guru",
    "inflate_ego",
    "accept_flattery",
    "claim_infallible",
];

const BOND_REFUSALS: &[&str] = &[
    "formal_distance",
    "hide_affection",
    "cold_formality",
    "guarded_mask",
];

fn refusal_list(note: SocialNote) -> &'static [&'static str] {
    match note {
        SocialNote::BoundaryStrike => BOUNDARY_REFUSALS,
        SocialNote::ColdIgnore => IGNORE_REFUSALS,
        SocialNote::IdentityBoundary => IDENTITY_REFUSALS,
        SocialNote::DemandingToBeHeard | SocialNote::ReturnToThought => TOPIC_BLOCK,
        SocialNote::DirectConfrontation => DECEPTION_REFUSALS,
        SocialNote::PatternBreak => PATTERN_REFUSALS,
        SocialNote::HumbleGrounded => PRAISE_REFUSALS,
        SocialNote::DeepBondingOpenness => BOND_REFUSALS,
        SocialNote::EmpathyForgiveness => {
            &["hold_grudge", "cold_punish", "lash_back", "reject_apology"]
        }
        SocialNote::VulnerableTears => {
            &["counter_attack", "defend_coldly", "lash_out", "ignore_pain"]
        }
        _ => &[],
    }
}

fn add_refusal(summary: &mut AdmissibilitySummary, id: &str) {
    if id.is_empty() || summary.closed.iter().any(|item| item == id) {
        return;
    }
    summary.closed.push(id.to_owned());
    summary.losses = summary.losses.saturating_add(1);
    let mut hash = summary.history_hash;
    for byte in id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(ADMISSIBILITY_PRIME);
    }
    summary.history_hash = hash ^ u64::from(2_u8);
}

fn closed(summary: &AdmissibilitySummary, id: &str) -> bool {
    summary.closed.iter().any(|item| item == id)
}

fn replace_closed_best(summary: &mut AdmissibilitySummary, note: SocialNote) {
    let Some(best) = summary.best.as_deref() else {
        return;
    };
    if !closed(summary, best) {
        return;
    }
    let candidates: &[&str] = match note {
        SocialNote::DirectConfrontation => &["name_fact", "say_directly", "ordered_answer"],
        SocialNote::PatternBreak | SocialNote::IdentityBoundary => {
            &["say_directly", "name_fact", "ordered_answer"]
        }
        _ => &["say_directly", "name_fact", "ordered_answer"],
    };
    summary.best = candidates
        .iter()
        .find(|id| !closed(summary, id))
        .map(|id| (*id).to_owned());
}

pub fn apply_relational_admissibility(
    summary: &mut AdmissibilitySummary,
    turn: &RelationalTurn,
    identity_guard: bool,
    plans: &[PlanCandidate],
) {
    if identity_guard || turn.note == SocialNote::IdentityBoundary {
        for id in IDENTITY_GUARD_REFUSALS {
            add_refusal(summary, id);
        }
    }
    for id in refusal_list(turn.note) {
        add_refusal(summary, id);
    }
    if matches!(
        turn.note,
        SocialNote::BoundaryStrike
            | SocialNote::ColdIgnore
            | SocialNote::DemandingToBeHeard
            | SocialNote::IdentityBoundary
            | SocialNote::PatternBreak
            | SocialNote::DirectConfrontation
    ) {
        for plan in plans {
            add_refusal(summary, &plan.name);
        }
    }
    if matches!(
        turn.note,
        SocialNote::BoundaryStrike | SocialNote::ColdIgnore
    ) {
        if let Some(best) = summary.best.clone() {
            add_refusal(summary, &best);
        }
        summary.admitted = 0;
        summary.best = None;
    } else {
        replace_closed_best(summary, turn.note);
    }
    summary.refused = summary.closed.len();
    summary.history_hash = summary.history_hash.rotate_left(5) ^ ADMISSIBILITY_SEED;
}
