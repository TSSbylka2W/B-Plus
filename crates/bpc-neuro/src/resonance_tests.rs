use super::{ExternalResonance, RESONANCE_THRESHOLD_MILLI, apply_to_policy, bind};
use crate::mind_systems::parliament::Faction;
use crate::social_note::SocialNote;
use crate::somatic::ImpulseKind;
use crate::speech_policy::SpeechPolicy;
use crate::workspace::GlobalWorkspace;
use std::fs;

fn temp_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "bpc-resonance-{name}-{}-{}",
        std::process::id(),
        crate::senses::unix_millis()
    ));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(root.join(".bpc"));
    root
}

#[test]
fn external_synchrony_binds_impulse_when_threshold_reached() {
    let calm = bind(
        0x1234_u64,
        Some(ImpulseKind::GentleSupport),
        Faction::Social,
        None,
        SocialNote::DeepBondingOpenness,
        0.8,
        ExternalResonance {
            resonance_milli: 0,
            synchrony_milli: 0,
        },
    );
    assert!(!calm.synchronized);
    assert!(calm.impulse.is_none());
    let bound = bind(
        0x1234_u64,
        Some(ImpulseKind::GentleSupport),
        Faction::Social,
        None,
        SocialNote::DeepBondingOpenness,
        0.8,
        ExternalResonance {
            resonance_milli: 800,
            synchrony_milli: 900,
        },
    );
    assert!(bound.synchronized);
    assert!(bound.coherence_milli >= RESONANCE_THRESHOLD_MILLI);
    assert_eq!(bound.impulse, Some(ImpulseKind::GentleSupport));
    assert!(bound.contributors >= 3);
}

#[test]
fn resonance_applies_to_speech_policy_impulse_and_directive() {
    let root = temp_root("policy");
    let mut workspace = GlobalWorkspace::new();
    let mut report = workspace.step(&root, "привет");
    report.neuromod.bonding = 0.85;
    report.social_note = SocialNote::DeepBondingOpenness;
    report.resonance = bind(
        0x777_u64,
        Some(ImpulseKind::GentleSupport),
        Faction::Social,
        report.geodesic.as_ref(),
        SocialNote::DeepBondingOpenness,
        0.85,
        ExternalResonance {
            resonance_milli: 850,
            synchrony_milli: 950,
        },
    );
    let mut policy = SpeechPolicy::from_report(&report);
    assert_eq!(policy.impulse, ImpulseKind::GentleSupport);
    assert!(policy.directive.contains("фазовый резонанс"));
    apply_to_policy(&mut policy, report.resonance);
    assert_eq!(policy.impulse, ImpulseKind::GentleSupport);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn geodesic_step_participates_in_resonance_binding() {
    let mut workspace = GlobalWorkspace::new();
    let root = temp_root("geodesic");
    let report = workspace.step(&root, "расскажи, что ты чувствуешь");
    if let Some(step) = report.geodesic.as_ref() {
        let bound = bind(
            0x999_u64,
            Some(ImpulseKind::GentleSupport),
            Faction::Social,
            Some(step),
            SocialNote::EmpathyForgiveness,
            0.75,
            ExternalResonance {
                resonance_milli: 750,
                synchrony_milli: 820,
            },
        );
        assert!(bound.synchronized);
        assert!(bound.contributors >= 4);
    }
    let _ = fs::remove_dir_all(&root);
}
