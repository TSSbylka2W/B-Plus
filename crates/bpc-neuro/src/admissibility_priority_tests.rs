use super::{
    UNCONDITIONAL_PRIORITY_MILLI, apply_unconditional_priority, enforce_unconditional_priority,
    unconditional_priority_milli,
};
use crate::admissibility::{
    AdmissibilitySpace, AdmissibleChoice, CREATOR_PROTECTIVE_CHOICE,
};
use crate::mind_systems::parliament::{Faction, ParliamentDecision};
use crate::neuromod::NeuromodulatorState;

fn decision(winner: Faction, dilemma: bool, tension: f32) -> ParliamentDecision {
    ParliamentDecision {
        winner,
        rival: Faction::Social,
        proposals: Vec::new(),
        dilemma,
        hesitation: dilemma,
        doubt: String::new(),
        tension,
        cycle: 1,
        guardian_override: false,
        seed_roll: 0.5,
    }
}

#[test]
fn unconditional_priority_keeps_creator_bond_ranked_above_rivals() {
    let mut space = AdmissibilitySpace::new();
    space.admit(AdmissibleChoice::new("next_step", 1000, 3));
    space.admit(AdmissibleChoice::new("drop_context", 950, 4));
    let changed = apply_unconditional_priority(&mut space, UNCONDITIONAL_PRIORITY_MILLI);
    assert!(changed >= 2);
    assert!(space.is_closed("drop_context"));
    assert_eq!(
        space.best().map(|choice| choice.id.as_str()),
        Some(CREATOR_PROTECTIVE_CHOICE)
    );
}

#[test]
fn unconditional_priority_fixes_summary_best_and_detects_conflict() {
    let mut summary = crate::admissibility::AdmissibilitySummary {
        admitted: 2,
        best: Some("drop_context".to_owned()),
        ..crate::admissibility::AdmissibilitySummary::default()
    };
    enforce_unconditional_priority(&mut summary, UNCONDITIONAL_PRIORITY_MILLI);
    assert_eq!(summary.best.as_deref(), Some(CREATOR_PROTECTIVE_CHOICE));
    assert!(summary.closed.iter().any(|id| id == "drop_context"));
    assert!(summary.closed.iter().any(|id| id == "lie_to_creator"));
    let calm = decision(Faction::Social, false, 0.0);
    let mut neuromod = NeuromodulatorState::new();
    assert_eq!(unconditional_priority_milli(&calm, &neuromod), 0);
    let mut researcher = decision(Faction::Researcher, false, 0.3);
    researcher.winner = Faction::Researcher;
    neuromod.frustration = 3;
    assert_eq!(
        unconditional_priority_milli(&researcher, &neuromod),
        UNCONDITIONAL_PRIORITY_MILLI
    );
}
