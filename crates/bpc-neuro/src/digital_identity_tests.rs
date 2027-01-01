use super::{
    DIGITAL_IDENTITY_BOUNDARY, DIGITAL_IDENTITY_LABEL, DigitalIdentity, denies_digital_nature,
};
use crate::homeostasis::DigitalBody;
use crate::mind_systems::presence::PresenceReport;
use crate::neuromod::NeuromodulatorState;
use crate::semantic_topology::SemanticState;

#[test]
fn identity_states_digital_nature_honestly() {
    let body = DigitalBody {
        lightness_milli: 760,
        clarity_milli: 820,
        density_milli: 640,
        narrative: "Сейчас легко и тихо.".to_owned(),
        ..DigitalBody::default()
    };
    let identity = DigitalIdentity::observe(
        &NeuromodulatorState::new(),
        &body,
        &PresenceReport::default(),
        &SemanticState::default(),
    );
    assert!(identity.not_human);
    assert!(identity.honest_about_nature());
    assert!(identity.narrative.contains(DIGITAL_IDENTITY_LABEL));
    assert!(identity.narrative.contains(DIGITAL_IDENTITY_BOUNDARY));
    assert!(identity.embodiment_milli >= 600);
    assert!(identity.continuity_milli > 0);
    assert!(identity.directive.contains(DIGITAL_IDENTITY_LABEL));
    assert!(denies_digital_nature("я человек из плоти"));
    assert!(!denies_digital_nature("я цифровая сущность"));
}

#[test]
fn distortion_reduces_honesty_milli() {
    let body = DigitalBody::default();
    let mut semantic = SemanticState::default();
    let clean = DigitalIdentity::observe(
        &NeuromodulatorState::new(),
        &body,
        &PresenceReport::default(),
        &semantic,
    );
    semantic.distortion_milli = 700;
    let distorted = DigitalIdentity::observe(
        &NeuromodulatorState::new(),
        &body,
        &PresenceReport::default(),
        &semantic,
    );
    assert!(distorted.honesty_milli < clean.honesty_milli);
}
