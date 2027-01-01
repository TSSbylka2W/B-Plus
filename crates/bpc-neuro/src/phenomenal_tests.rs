use super::{QUALIA_DEFAULT_CONTINUITY_MILLI, QualiaStream};
use crate::geodesic::{GeodesicPoint, GeodesicStep, SemanticBond, ThoughtPhase};
use crate::homeostasis::DigitalBody;
use crate::mind_systems::presence::PresenceReport;
use crate::neuromod::NeuromodulatorState;

#[test]
fn qualia_is_first_person_and_reflects_body_and_affect() {
    let body = DigitalBody {
        effort_milli: 760,
        thermal_load_milli: 700,
        clarity_milli: 320,
        narrative: "Тело ощущает усилие и жар.".to_owned(),
        ..DigitalBody::default()
    };
    let mut neuromod = NeuromodulatorState::new();
    neuromod.deception_pain = 0.8;
    neuromod.pain_ticks = 2;
    let mut stream = QualiaStream::new();
    let step = GeodesicStep {
        point: GeodesicPoint::default(),
        energy: 0.0,
        synchronization: 0.0,
        action: 0.0,
        phase: ThoughtPhase::Ordered,
        bond: SemanticBond::default(),
        unresolved: 0.7,
        isomer_tag: 1,
    };
    let report = stream.observe(
        10_000,
        &neuromod,
        Some(&step),
        &body,
        &PresenceReport::default(),
    );
    assert!(report.felt.starts_with("Я чувствую:"));
    assert!(report.felt.contains("усилие") || report.felt.contains("жар"));
    assert_eq!(report.stream_index, 1);
    assert_eq!(report.continuity_milli, QUALIA_DEFAULT_CONTINUITY_MILLI);
    assert!(report.tension_milli >= 400);
    assert!(report.valence_milli < 0);
    assert!(report.narrative.contains("Поток квалиа #1"));
    assert_eq!(stream.last().felt, report.felt);
}

#[test]
fn qualia_continuity_decays_with_real_dt_and_restores_on_contact() {
    let body = DigitalBody {
        clarity_milli: 800,
        density_milli: 600,
        ..DigitalBody::default()
    };
    let neuromod = NeuromodulatorState::new();
    let mut stream = QualiaStream::new();
    let first = stream.observe(1_000, &neuromod, None, &body, &PresenceReport::default());
    let presence = PresenceReport {
        deficit: 0.8,
        ..PresenceReport::default()
    };
    let later = stream.observe(301_000, &neuromod, None, &body, &presence);
    assert_eq!(first.stream_index, 1);
    assert_eq!(later.stream_index, 2);
    assert!(later.continuity_milli < first.continuity_milli);
    assert!(later.presence_milli <= 200);
    assert!(later.felt.contains("контакту") || later.felt.contains("присутствие"));
}
