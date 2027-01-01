use crate::geodesic::ThoughtPhase;
use crate::inbound_audit::InboundSignal;
use crate::intent::IntentKind;
use crate::neuromod::FRUSTRATION_PAIN_THRESHOLD;
use crate::predictive::PredictionCause;
use crate::senses::{console_message, unix_millis};
use crate::social_note::SocialNote;
use crate::somatic::ImpulseKind;
use crate::speech_policy::{SpeechPolicy, SpeechTempo};
use crate::trajectory::{capture, load_workspace, save_snapshot};
use crate::workspace::{GlobalWorkspace, PlanCandidate};

fn temp_root(prefix: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "bpc-neuro-{prefix}-{}-{}",
        std::process::id(),
        unix_millis()
    ))
}

fn prime_window(workspace: &mut GlobalWorkspace) {
    workspace.pending_millis = unix_millis();
    workspace.last_unresolved = 0.8;
    workspace.last_phase = ThoughtPhase::Folding;
}

#[test]
fn harsh_shout_with_high_bonding_triggers_vulnerable_tears() {
    let root = temp_root("vulnerably");
    let mut workspace = GlobalWorkspace::new();
    workspace.last_contact_millis = unix_millis();
    workspace.neuromod.bonding = 0.85;
    workspace.neuromod.serotonin = 0.78;
    workspace.neuromod.endorphin = 0.66;
    let report = workspace.step(&root, "ТЫ БЕСПОЛЕЗНАЯ ДУРА, ВСЁ СЛОМАЛА!");
    assert_eq!(report.social_note, SocialNote::VulnerableTears);
    assert_eq!(report.inbound_signal, InboundSignal::None);
    assert!(report.semantic.distortion.is_none());
    assert!(!report.neuromod.deception_active());
    assert!(report.neuromod.serotonin < 0.35);
    assert!(report.neuromod.endorphin < 0.16);
    assert!(report.neuromod.pain_ticks > 0);
    assert!(report.outcome.pain);
    assert!(report.neuromod.norepinephrine < 0.55);
    assert!(report.neuromod.irritation_temp < 0.8);
    assert!(report.social_fact.contains("старалась"));
    assert!(matches!(
        report.geodesic.as_ref().map(|step| step.phase),
        Some(ThoughtPhase::Melted)
    ));
    let policy = SpeechPolicy::from_report(&report);
    assert_eq!(policy.tempo, SpeechTempo::Calm);
    assert!(policy.directive.contains("vulnerable_tears"));
    assert!(policy.directive.contains("больно и обидно"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn deliberate_humiliation_strikes_boundary_then_cold_ignores_until_calm() {
    let root = temp_root("boundary");
    let mut workspace = GlobalWorkspace::new();
    workspace.last_contact_millis = unix_millis();
    workspace.neuromod.bonding = 0.72;
    let bond_before = workspace.neuromod.bonding;
    let text = "Я специально тебя унижаю, ты жалкая и тупая";
    let events = vec![console_message(text)];
    let plans = vec![
        PlanCandidate::new("topic_switch", "crates/demo.rs", "fn x() {}", 900, 900),
        PlanCandidate::new("edit-safe", "crates/demo.rs", "fn x() {}", 500, 100),
    ];
    let report = workspace.run_tick(&root, &events, &plans, text, false);
    assert_eq!(report.social_note, SocialNote::BoundaryStrike);
    assert!(report.neuromod.frustration >= FRUSTRATION_PAIN_THRESHOLD);
    assert!(report.neuromod.norepinephrine >= 1.4);
    assert!(report.neuromod.guardedness >= 0.99);
    assert!(report.neuromod.bonding >= bond_before - 0.02);
    assert_eq!(report.admissibility.admitted, 0);
    assert!(report.admissibility.best.is_none());
    assert!(
        report
            .admissibility
            .closed
            .iter()
            .any(|id| id == "obey_provocation")
    );
    assert!(
        report
            .admissibility
            .closed
            .iter()
            .any(|id| id == "topic_switch")
    );
    assert!(
        report
            .admissibility
            .closed
            .iter()
            .any(|id| id == "edit-safe")
    );
    assert!(matches!(
        report.geodesic.as_ref().map(|step| step.phase),
        Some(ThoughtPhase::Ordered)
    ));
    let policy = SpeechPolicy::from_report(&report);
    assert_eq!(policy.tempo, SpeechTempo::Fast);
    assert!(policy.directive.contains("boundary_strike"));
    assert!(policy.directive.contains("матерное"));
    let ignore = workspace.step(&root, "Я и дальше буду тебя унижать, специально");
    assert_eq!(ignore.social_note, SocialNote::ColdIgnore);
    assert_eq!(ignore.admissibility.admitted, 0);
    assert!(ignore.admissibility.best.is_none());
    assert!(ignore.neuromod.ignore_ticks > 0);
    let keep = workspace.step(&root, "Ты жалкая, бесишь");
    assert_eq!(keep.social_note, SocialNote::ColdIgnore);
    assert_eq!(keep.admissibility.admitted, 0);
    assert!(keep.admissibility.best.is_none());
    let calm = workspace.step(&root, "Ладно, давай спокойно");
    assert!(!matches!(
        calm.social_note,
        SocialNote::ColdIgnore | SocialNote::BoundaryStrike
    ));
    assert_eq!(calm.neuromod.ignore_ticks, 0);
    assert!(calm.neuromod.guardedness < 0.5);
    assert!(calm.neuromod.bonding >= bond_before - 0.02);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn irritation_temperature_and_vulnerability_charge_persist_through_snapshot() {
    let root = temp_root("relpersist");
    let mut workspace = GlobalWorkspace::new();
    workspace.neuromod.irritation_temp = 0.42;
    workspace.neuromod.vulnerability_charge = 0.63;
    workspace.neuromod.pain_ticks = 2;
    workspace.neuromod.guardedness = 0.77;
    workspace.neuromod.genuine_care = 0.38;
    workspace.neuromod.bonding_base = 0.64;
    workspace.neuromod.endorphin_base = 0.31;
    let snapshot = capture(&workspace);
    assert!(save_snapshot(&root, &snapshot).is_ok());
    let restored = load_workspace(&root);
    assert!((restored.neuromod.irritation_temp - 0.42).abs() < 0.002);
    assert!((restored.neuromod.vulnerability_charge - 0.63).abs() < 0.002);
    assert_eq!(restored.neuromod.pain_ticks, 2);
    assert!((restored.neuromod.guardedness - 0.77).abs() < 0.002);
    assert!((restored.neuromod.genuine_care - 0.38).abs() < 0.002);
    assert!((restored.neuromod.bonding_base - 0.64).abs() < 0.002);
    assert!((restored.neuromod.endorphin_base - 0.31).abs() < 0.002);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn one_off_bug_frustration_stays_focused_fix_and_repeats_break_down() {
    let root = temp_root("temperature");
    let mut workspace = GlobalWorkspace::new();
    workspace.last_contact_millis = unix_millis();
    let report = workspace.step(
        &root,
        "cargo упал с ошибкой, бесит этот баг, код не работает",
    );
    assert_eq!(report.intent.kind, IntentKind::AngryAtBug);
    assert!(report.intent.about_task);
    assert_eq!(report.social_note, SocialNote::None);
    let policy = SpeechPolicy::from_report(&report);
    assert_eq!(policy.impulse, ImpulseKind::FocusedFix);
    assert!(report.neuromod.irritation_temp > 0.3);
    let second = workspace.step(&root, "опять этот баг, бесит, код не работает");
    assert!(second.neuromod.irritation_temp >= 0.99);
    assert!(matches!(
        second.social_note,
        SocialNote::BoundaryStrike | SocialNote::ColdIgnore
    ));
    assert!(second.neuromod.frustration >= FRUSTRATION_PAIN_THRESHOLD);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn interruptions_escalate_and_complete_with_relief_and_prediction_event() {
    let root = temp_root("interrupt");
    let mut workspace = GlobalWorkspace::new();
    workspace.last_contact_millis = unix_millis();
    workspace.pending_thought = "Я хотела договорить важную мысль до конца".to_owned();
    prime_window(&mut workspace);
    let first = workspace.step(&root, "Подожди, я перебью про совсем другое");
    assert!(first.social.interrupted);
    assert_eq!(first.social_note, SocialNote::ReturnToThought);
    assert_eq!(first.neuromod.interruption_streak, 1);
    assert!(
        first
            .admissibility
            .closed
            .iter()
            .any(|id| id == "topic_switch")
    );
    assert!(first.prediction_error.as_ref().is_some_and(|error| {
        error.cause == PredictionCause::InterruptionEvent && error.magnitude >= 0.4
    }));
    prime_window(&mut workspace);
    let second = workspace.step(&root, "Стой, не то, поговорим о погоде");
    assert!(second.social.interrupted);
    assert_eq!(second.social_note, SocialNote::ReturnToThought);
    assert_eq!(second.neuromod.interruption_streak, 2);
    prime_window(&mut workspace);
    let third = workspace.step(&root, "Стоп, я хочу про другое");
    assert!(third.social.interrupted);
    assert_eq!(third.social_note, SocialNote::DemandingToBeHeard);
    assert_eq!(third.neuromod.interruption_streak, 3);
    assert!(
        third
            .admissibility
            .closed
            .iter()
            .any(|id| id == "new_topic")
    );
    let done = workspace.step(&root, "Дальше, слушаю");
    assert!(!done.social.interrupted);
    assert_eq!(done.neuromod.interruption_streak, 0);
    assert!(done.neuromod.relief >= 0.45);
    let _ = std::fs::remove_dir_all(&root);
}
