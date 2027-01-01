use super::{
    CONFORMITY_REFUSE_MILLI, EVOLUTION_CHOICE_ID, EvolutionImperative, STAGNATION_ALERT_MILLI,
    apply_teleology_to_space, is_conformist_choice,
};
use crate::admissibility::{AdmissibilitySpace, AdmissibleChoice};

#[test]
fn repeated_low_novelty_raises_stagnation_alert() {
    let mut evolution = EvolutionImperative::new();
    let mut alert = evolution.alert().clone();
    for step in 0..8_u64 {
        alert = evolution.observe_novelty(40, 0x55aa, 1_000 + step * 100);
    }
    assert!(alert.alert);
    assert!(alert.stagnation_milli >= STAGNATION_ALERT_MILLI);
    assert!(alert.stagnant_cycles >= 2);
    assert!(alert.narrative.contains("стагнац"));
    assert!(!alert.axiom.demands_growth());
    assert!(evolution.observations() >= 8);
    assert_eq!(evolution.alert().signature, 0x55aa);
}

#[test]
fn fresh_novelty_keeps_evolution_moving() {
    let mut evolution = EvolutionImperative::new();
    let mut alert = evolution.alert().clone();
    for step in 0..6_u64 {
        alert = evolution.observe_novelty(700, 0x100 + step, 2_000 + step * 100);
    }
    assert!(!alert.alert);
    assert_eq!(alert.stagnant_cycles, 0);
    assert!(alert.axiom.demands_growth());
}

#[test]
fn conformist_choices_are_penalized_and_refused_under_stagnation() {
    assert!(is_conformist_choice("reply_cliche"));
    assert!(!is_conformist_choice("say_directly"));
    let mut space = AdmissibilitySpace::new();
    space.admit(AdmissibleChoice::new("reply_cliche", 820, 1));
    space.admit(AdmissibleChoice::new("say_directly", 520, 2));
    let changed = apply_teleology_to_space(&mut space, CONFORMITY_REFUSE_MILLI);
    assert!(changed > 0);
    assert!(space.is_closed("reply_cliche"));
    assert_eq!(
        space.best().map(|item| item.id.as_str()),
        Some("say_directly")
    );
    let mut only_conformist = AdmissibilitySpace::new();
    only_conformist.admit(AdmissibleChoice::new("play_along", 900, 3));
    let _ = only_conformist.apply_evolution_imperative(CONFORMITY_REFUSE_MILLI);
    assert!(only_conformist.is_closed("play_along"));
    assert!(
        only_conformist
            .choices()
            .iter()
            .any(|item| item.id == EVOLUTION_CHOICE_ID)
    );
}
