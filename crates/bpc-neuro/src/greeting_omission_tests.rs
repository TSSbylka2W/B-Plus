use crate::greeting_contact::{
    GREETING_BONDING_THRESHOLD, GREETING_OMISSION_FRUSTRATION, SESSION_PAUSE_MILLIS, evaluate,
};
use crate::intent::{IntentKind, predict_intent};
use crate::neuromod::{
    DOPAMINE_BASELINE, ENDORPHIN_BASELINE, NeuromodulatorState, SEROTONIN_BASELINE,
};
use crate::predictive::PredictionCause;
use crate::senses::unix_millis;
use crate::sft_dataset::{DEFAULT_SFT_COUNT, generate};
use crate::speech_policy::{SocialNote, SpeechPolicy, SpeechTempo};
use crate::trajectory::{capture, load_workspace, save_snapshot};
use crate::workspace::GlobalWorkspace;

fn temp_root(prefix: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "bpc-neuro-{prefix}-{}-{}",
        std::process::id(),
        unix_millis()
    ))
}

fn bonded_neuro() -> NeuromodulatorState {
    let mut state = NeuromodulatorState::new();
    state.bonding = 0.8;
    state.norepinephrine = 0.25;
    state.dopamine = 0.55;
    state.serotonin = 0.62;
    state.endorphin = 0.35;
    state
}

fn contact(
    now: u64,
    prior: u64,
    text: &str,
    intent: crate::intent::IntentPrediction,
    neuro: &NeuromodulatorState,
) -> crate::greeting_contact::ContactOutcome {
    evaluate(now, prior, false, text, intent, neuro, false)
}

#[test]
fn greeting_omission_triggers_only_for_quiet_first_contact_with_high_bond() {
    let now = 1_000_000_000_u64;
    let prior = now - SESSION_PAUSE_MILLIS - 1;
    let neuro = bonded_neuro();
    let question = "почему проверка памяти не сошлась с логом?";
    let calm = predict_intent(question, &[], &neuro);
    assert_eq!(calm.kind, IntentKind::Question);
    let hit = contact(now, prior, question, calm, &neuro);
    assert!(hit.greeting_omission);
    assert!(hit.new_session);
    assert!(!hit.repaired);
    let greeted_text = "Привет! Почему проверка памяти не сошлась с логом?";
    let greeted = predict_intent(greeted_text, &[], &neuro);
    assert!(!contact(now, prior, greeted_text, greeted, &neuro).greeting_omission);
    assert!(!contact(now, now - 5_000, question, calm, &neuro).greeting_omission);
    let mut low_bond = neuro;
    low_bond.bonding = 0.3;
    assert!(!contact(now, prior, question, calm, &low_bond).greeting_omission);
    let angry_text = "меня бесит этот баг, cargo опять падает с ошибкой";
    let angry = predict_intent(angry_text, &[], &neuro);
    assert_eq!(angry.kind, IntentKind::AngryAtBug);
    assert!(!contact(now, prior, angry_text, angry, &neuro).greeting_omission);
    assert!(!evaluate(now, prior, false, question, calm, &neuro, true).greeting_omission);
    let mut urgent = neuro;
    urgent.norepinephrine = 0.8;
    assert!(!contact(now, prior, question, calm, &urgent).greeting_omission);
    let repaired = evaluate(
        now,
        now - 5_000,
        true,
        "продолжаю, что там по логу?",
        calm,
        &neuro,
        false,
    );
    assert!(repaired.repaired);
    assert!(!repaired.greeting_omission);
    let mut mood = bonded_neuro();
    mood.dopamine = 0.55;
    mood.endorphin = 0.35;
    mood.frustration = 0;
    mood.apply_greeting_omission();
    assert!((mood.dopamine - 0.43).abs() < 0.001);
    assert!((mood.endorphin - 0.23).abs() < 0.001);
    assert_eq!(mood.frustration, GREETING_OMISSION_FRUSTRATION);
    assert!(!mood.is_pain());
}

#[test]
fn greeting_omission_adjusts_mood_repairs_and_persists_flag() {
    let root = temp_root("omission");
    let mut workspace = GlobalWorkspace::new();
    workspace.last_contact_millis = unix_millis().saturating_sub(SESSION_PAUSE_MILLIS + 5_000);
    workspace.neuromod.bonding = 0.8;
    workspace.neuromod.dopamine = 0.55;
    workspace.neuromod.serotonin = 0.62;
    workspace.neuromod.endorphin = 0.35;
    let report = workspace.step(
        &root,
        "почему вчерашняя проверка памяти не сошлась с логом?",
    );
    assert!(report.social.greeting_omission);
    assert_eq!(
        report.prediction_error.as_ref().map(|error| error.cause),
        Some(PredictionCause::GreetingOmission)
    );
    assert!(
        report
            .prediction_error
            .as_ref()
            .is_some_and(|error| !error.attention_capture)
    );
    assert!(report.neuromod.frustration >= GREETING_OMISSION_FRUSTRATION);
    assert!(!report.outcome.pain);
    let policy = SpeechPolicy::from_report(&report);
    assert_eq!(policy.tempo, SpeechTempo::Calm);
    assert_eq!(policy.social_note, SocialNote::PlayfulReproach);
    assert!(policy.directive.contains("привет"));
    let snapshot = capture(&workspace);
    assert!(save_snapshot(&root, &snapshot).is_ok());
    let restored = load_workspace(&root);
    assert!(restored.greeting_omission);
    assert!(restored.last_contact_millis > 0);
    let next = workspace.step(&root, "продолжаю, что там по логу?");
    assert!(!next.social.greeting_omission);
    assert_eq!(next.neuromod.frustration, 0);
    assert!(next.neuromod.serotonin >= SEROTONIN_BASELINE);
    assert!(next.neuromod.bonding >= GREETING_BONDING_THRESHOLD);
    assert!(next.neuromod.dopamine >= DOPAMINE_BASELINE);
    assert!(next.neuromod.endorphin >= ENDORPHIN_BASELINE);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn urgent_first_contact_skips_offense_and_stays_fast() {
    let root = temp_root("urgent");
    let mut workspace = GlobalWorkspace::new();
    workspace.last_contact_millis = unix_millis().saturating_sub(SESSION_PAUSE_MILLIS + 5_000);
    workspace.neuromod.bonding = 0.8;
    let report = workspace.step(&root, "меня бесит этот баг, cargo опять падает с ошибкой");
    assert!(!report.social.greeting_omission);
    assert_ne!(
        report.prediction_error.as_ref().map(|error| error.cause),
        Some(PredictionCause::GreetingOmission)
    );
    let policy = SpeechPolicy::from_report(&report);
    assert_eq!(policy.tempo, SpeechTempo::Fast);
    assert_eq!(policy.social_note, SocialNote::None);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn sft_dataset_contains_calm_greeting_omission_examples() {
    let examples = generate(DEFAULT_SFT_COUNT);
    assert_eq!(examples.len(), DEFAULT_SFT_COUNT);
    let omitted: Vec<_> = examples
        .iter()
        .filter(|example| example.playful_reproach)
        .collect();
    assert_ne!(omitted.len(), 0);
    assert!(
        omitted
            .iter()
            .all(|example| example.tempo == SpeechTempo::Calm)
    );
    assert!(
        omitted
            .iter()
            .all(|example| example.system.contains("playful_reproach=true"))
    );
    assert!(
        omitted
            .iter()
            .any(|example| example.assistant.to_lowercase().contains("привет"))
    );
    let unique: std::collections::HashSet<&str> = omitted
        .iter()
        .map(|example| example.assistant.as_str())
        .collect();
    assert!(unique.len() >= 15);
}
