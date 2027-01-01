use crate::ask_bridge::prepare;
use crate::dmn::{DefaultModeNetwork, SpontaneousKind};
use crate::embodiment::probe_rust;
use crate::intent::{IntentKind, predict_intent};
use crate::neuromod::NeuromodulatorState;
use crate::senses::{console_message, unix_millis};
use crate::sft_dataset::{DEFAULT_SFT_COUNT, generate, to_jsonl};
use crate::somatic::{ImpulseKind, choose_impulse};
use crate::speech_policy::SpeechPolicy;
use crate::state_tensor::{MEMORY_DIM, MEMORY_SLOTS, StateTensor, THOUGHT_DIM};
use crate::trajectory::{capture, load_workspace, restore, save_snapshot};
use crate::workspace::GlobalWorkspace;

fn temp_root(prefix: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "bpc-neuro-{prefix}-{}-{}",
        std::process::id(),
        unix_millis()
    ))
}

fn stable_tensor() -> StateTensor {
    StateTensor {
        arousal: 0.45,
        bonding: 0.65,
        dopamine: 0.9,
        serotonin: 0.7,
        endorphin: 0.8,
        human_context: 0.9,
        thought: [0.6_f32; THOUGHT_DIM],
        memory_trace: [[0.0_f32; MEMORY_DIM]; MEMORY_SLOTS],
        ..StateTensor::default()
    }
}

#[test]
fn intent_forecasts_multi_step_and_anger_targets_task() {
    let calm = NeuromodulatorState::new();
    let angry = predict_intent(
        "меня бесит этот баг, компилятор падает с ошибкой в cargo",
        &[],
        &calm,
    );
    assert_eq!(angry.kind, IntentKind::AngryAtBug);
    assert!(angry.about_task);
    assert!(!angry.needs_comfort);
    assert_eq!(angry.forecast[0], "give_fix_without_comfort");
    assert_eq!(angry.forecast.len(), 3);
    let heavy = predict_intent("устал и тяжело", &[], &calm);
    assert_eq!(heavy.kind, IntentKind::Heavy);
    assert!(heavy.needs_comfort);
    assert_eq!(heavy.forecast[0], "stay_close");
    let joy = predict_intent("получилось, победа, круто", &[], &calm);
    assert_eq!(joy.kind, IntentKind::Joy);
    assert_eq!(joy.forecast[0], "share_joy");
    let greeting = predict_intent("привет, Настя, как ты?", &[], &calm);
    assert_eq!(greeting.kind, IntentKind::Greeting);
}

#[test]
fn long_struggle_builds_inertia_and_releases_relief() {
    let mut state = NeuromodulatorState::new();
    let fresh = choose_impulse(&stable_tensor(), &state);
    for _ in 0..4 {
        state.observe_failure(1);
    }
    assert!(state.effort_charge() > 0.2);
    assert!(state.relief_charge() < 0.1);
    let burst = state.observe_outcome(200, 950, 4);
    assert!(burst);
    assert!(state.relief_charge() > 0.25);
    let after = choose_impulse(&stable_tensor(), &state);
    assert!(
        after.scores[ImpulseKind::Celebrate.index()] > fresh.scores[ImpulseKind::Celebrate.index()]
    );
    assert_eq!(after.winner, ImpulseKind::Celebrate);
    state.tick();
    assert!(state.effort_charge() > 0.0);
}

#[test]
fn dmn_scans_real_life_memories_for_contradictions() {
    let root = temp_root("contradiction");
    let older = bpc_vault::append_episode(
        &root,
        &bpc_vault::LifeEpisode::new(
            1_700_000_000_000,
            0.8,
            0.6,
            "project",
            "сборка получилось хорошо",
        ),
    );
    let newer = bpc_vault::append_episode(
        &root,
        &bpc_vault::LifeEpisode::new(
            1_700_000_001_000,
            -0.8,
            0.6,
            "project",
            "сборка сломал ошибка",
        ),
    );
    assert!(older.is_ok() && newer.is_ok());
    let mut dmn = DefaultModeNetwork::new();
    let report = dmn.tick(
        &root,
        &[0.0_f32; THOUGHT_DIM],
        &[[0.0_f32; MEMORY_DIM]; MEMORY_SLOTS],
        &[],
        true,
        1_700_000_002_000,
    );
    assert!(report.is_some());
    if let Some(thought) = report {
        assert_eq!(thought.kind, SpontaneousKind::Contradiction);
        assert!(thought.text.contains("Противоречие"));
        assert_ne!(thought.memory_id, "");
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn trajectory_snapshot_restores_state_and_identity() {
    let root = temp_root("trajectory");
    let mut workspace = load_workspace(&root);
    let events = vec![console_message("устал, тяжело")];
    let report = workspace.run_tick(&root, &events, &[], "устал", false);
    assert!(report.geodesic.is_some());
    let snapshot = capture(&workspace);
    assert!(snapshot.geodesic_point.is_some());
    assert!(save_snapshot(&root, &snapshot).is_ok());
    let restored_workspace = load_workspace(&root);
    let (restored_point, restored_isomer) = restored_workspace.runtime_geodesic_tail();
    assert!(restored_point.is_some());
    assert!(restored_isomer.is_some());
    assert_eq!(
        restored_workspace.semantic_identity(),
        workspace.semantic_identity()
    );
    assert!(
        restored_workspace
            .thought
            .iter()
            .zip(workspace.thought.iter())
            .all(|(left, right)| (left - right).abs() < 1.0e-3)
    );
    let restored = load_workspace(&root);
    let mut copy = GlobalWorkspace::new();
    restore(&mut copy, &capture(&restored));
    assert_eq!(copy.semantic_identity(), workspace.semantic_identity());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn embodied_probe_changes_neuromod_after_real_verdict() {
    let rejected = probe_rust("fn broken( {");
    assert!(!rejected.accepted());
    assert!(rejected.pain > 0.0);
    let accepted = probe_rust("fn main() {}");
    assert!(accepted.accepted());
    let root = temp_root("embodied");
    let mut workspace = GlobalWorkspace::new();
    let invalid = workspace.test_hypothesis(
        crate::verify_pool::CodeLanguage::Rust,
        "hypothesis.rs",
        "fn broken( {",
    );
    assert!(!invalid.accepted());
    assert!(workspace.neuromod.frustration > 0);
    let valid = workspace.test_hypothesis(
        crate::verify_pool::CodeLanguage::Rust,
        "hypothesis.rs",
        "fn main() {}",
    );
    assert!(valid.accepted());
    assert_eq!(workspace.neuromod.frustration, 0);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn prepared_ask_grounds_memory_and_penalizes_cliches() {
    let root = temp_root("askbridge");
    let episode = bpc_vault::append_episode(
        &root,
        &bpc_vault::LifeEpisode::new(
            unix_millis(),
            0.3,
            0.5,
            "dialogue",
            "после разговора стало спокойнее и яснее",
        ),
    );
    assert!(episode.is_ok());
    let prepared = prepare(&root, "Привет, Настя! Как ты?");
    assert!(prepared.vault_nodes > 0);
    assert!(
        prepared.system_prompt.contains("импульс") || prepared.system_prompt.contains("Отвечай")
    );
    assert!(prepared.grounding.contains("identity:"));
    assert!(prepared.report.admissibility.admitted > 0);
    let policy = SpeechPolicy::from_report(&prepared.report);
    assert!(policy.penalty_for("", 0, "пожалуйста") > 0.0);
    assert!(policy.penalty_for("Привет, ", 0, "обращайтесь") > 0.0);
    let bound = policy.bind_vocabulary(&["пожалуйста".to_owned(), "привет".to_owned()]);
    assert!(bound.penalty_for("", 0, "привет") > 0.0);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn sft_dataset_is_bounded_and_cliche_free() {
    let examples = generate(DEFAULT_SFT_COUNT);
    assert_eq!(examples.len(), DEFAULT_SFT_COUNT);
    assert!((200..=500).contains(&examples.len()));
    for example in &examples {
        assert!(example.system.contains("contract:"));
        assert!(example.system.contains("memory="));
        assert!(example.system.contains("impulse="));
        let lower = example.assistant.to_lowercase();
        assert!(
            !crate::decoder_style::ROBOT_CLICHES
                .iter()
                .any(|cliche| lower.contains(cliche))
        );
    }
    assert_eq!(to_jsonl(5).lines().count(), 5);
}
