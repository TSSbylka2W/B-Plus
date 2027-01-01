use crate::decoder_style::VoiceDecoder;
use crate::neuromod::NeuromodulatorState;
use crate::senses::{
    ConversationMode, DeveloperTempo, SensoryEvent, SensoryKind, TempoState, affect_from_text,
    compiler_events, console_message, detect_human_context, message_events, unix_millis,
};
use crate::state_tensor::{MEMORY_DIM, MEMORY_SLOTS, StateTensor, TENSOR_DIM, THOUGHT_DIM};
use crate::workspace::{
    GlobalWorkspace, IdentityCore, PlanCandidate, WorkspaceConfig, censor_plan, rank_plans,
};

#[test]
fn dopamine_burst_boosts_plasticity_and_softens_threshold() {
    let mut state = NeuromodulatorState::new();
    let baseline_threshold = state.apply_threshold(1.0);
    let burst = state.observe_outcome(200, 900, 3);
    assert!(burst);
    assert!(state.is_burst());
    assert!(state.plasticity_boost >= 3.0);
    assert!(state.apply_threshold(1.0) < baseline_threshold);
    let boosted = state.stdp_learning_rate_milli(100);
    assert!(boosted >= 300);
    for _ in 0..6 {
        state.tick();
    }
    assert!(!state.is_burst());
}

#[test]
fn repeated_failures_trigger_pain_and_suppress_stdp() {
    let mut state = NeuromodulatorState::new();
    let mut pain = false;
    for _ in 0..5 {
        pain = state.observe_failure(1) || pain;
    }
    assert!(pain);
    assert!(state.is_pain());
    assert!(state.stdp_learning_rate_milli(100) < 100);
    assert!(state.apply_threshold(1.0) > 1.0);
}

#[test]
fn creator_resonance_raises_bonding_and_joint_burst() {
    let mut state = NeuromodulatorState::new();
    state.observe_creator_praise(2.5);
    assert!(state.bonding > 0.3);
    assert!(state.oxytocin_bias() > 0.0);
    let burst = state.observe_outcome_with_resonance(200, 200, 1, 2.5);
    assert!(burst);
    assert!(state.endorphin >= 1.0);
}

#[test]
fn senses_turn_creator_text_and_errors_into_events() {
    let events = message_events("src/lib.rs", "// Anastasia: help\nlet value = 1;\n");
    let first = events.first();
    assert!(first.is_some_and(|event| event.kind == SensoryKind::DirectMessage));
    assert!(events.iter().any(|event| event.creator_resonance >= 2.5));
    let voice = console_message("Anastasia, check parser");
    assert!(voice.is_interrupt());
    assert_eq!(voice.priority, 100);
    let errors = compiler_events("error[E0308]: mismatched types\n --> src/main.rs:4:1\n");
    assert_eq!(errors.len(), 1);
    assert_eq!(
        errors.first().map(|event| event.path.as_str()),
        Some("src/main.rs:4:1")
    );
}

#[test]
fn tempo_detects_saves_and_debug_bursts() {
    let mut tempo = DeveloperTempo::new();
    let base = 1_000_000_u64;
    for index in 0..5_u64 {
        let stamp = base + index * 500;
        tempo.observe(&SensoryEvent::at(
            SensoryKind::FileModified,
            "src/lib.rs",
            "save",
            stamp,
        ));
    }
    assert_eq!(tempo.state(base + 4_000), TempoState::IntenseDebug);
    assert!(tempo.save_rate(base + 4_000) >= 5);
}

#[test]
fn workspace_identity_is_root_and_censor_blocks_tests() {
    let identity = IdentityCore::load();
    assert!(identity.is_valid());
    assert_eq!(identity.creator, bpc_vault::CREATOR_NAME);
    let root = std::env::temp_dir().join("bpc-neuro-mind-test");
    let neuromod = NeuromodulatorState::new();
    let denied = censor_plan(
        &root,
        &PlanCandidate::new("edit-test", "tests/evil.rs", "fn x() {}", 500, 100),
        &neuromod,
    );
    assert!(!denied.allowed);
    let allowed = censor_plan(
        &root,
        &PlanCandidate::new("edit-safe", "crates/demo.rs", "fn x() {}", 500, 100),
        &neuromod,
    );
    assert!(allowed.allowed);
    let plans = vec![
        PlanCandidate::new("edit-test", "tests/evil.rs", "fn x() {}", 900, 900),
        PlanCandidate::new("edit-safe", "crates/demo.rs", "fn x() {}", 500, 100),
    ];
    let (scores, chosen) = rank_plans(&root, &plans, &[], &neuromod, 0.7);
    assert_eq!(scores.len(), 2);
    assert_eq!(chosen.map(|plan| plan.name), Some("edit-safe".to_owned()));
    let config = WorkspaceConfig::default();
    assert!(config.budget > 0);
}

#[test]
fn creator_empathy_mirrors_heavy_and_joy_signals() {
    let mut heavy = NeuromodulatorState::new();
    heavy.charge_tension(0.8);
    let before_bonding = heavy.bonding;
    let burst = heavy.mirror_creator(-0.8, 0.3);
    assert!(!burst);
    assert!(heavy.arousal < 0.8);
    assert!(heavy.bonding > before_bonding);
    let mut joy = NeuromodulatorState::new();
    let burst = joy.mirror_creator(0.8, 0.9);
    assert!(burst);
    assert!(joy.is_burst());
    assert!(joy.bonding > 0.3);
}

#[test]
fn human_context_switches_dialogue_mode() {
    let dialogue = vec![console_message("устал, тяжело, выгорел")];
    let context = detect_human_context(&dialogue, TempoState::Calm);
    assert_eq!(context.mode, ConversationMode::Dialogue);
    assert!(context.is_dialogue());
    let engineering = vec![
        SensoryEvent::new(SensoryKind::FileModified, "src/lib.rs", "save"),
        console_message("почини fn parse, cargo ругается на код"),
    ];
    let context = detect_human_context(&engineering, TempoState::Refactoring);
    assert_eq!(context.mode, ConversationMode::Engineering);
    let (heavy_valence, _) = affect_from_text("устал и тяжело");
    let (joy_valence, _) = affect_from_text("получилось, победа, круто");
    assert!(heavy_valence < 0.0);
    assert!(joy_valence > 0.0);
}

#[test]
fn state_tensor_is_raw_numeric_snapshot() {
    let base = 2_000_000_u64;
    let first = SensoryEvent::at(SensoryKind::FileModified, "src/lib.rs", "save", base);
    let second = SensoryEvent::at(SensoryKind::FileModified, "src/lib.rs", "save", base + 300);
    let events = vec![first, second];
    let mut tempo = DeveloperTempo::new();
    tempo.observe_all(&events);
    let neuromod = NeuromodulatorState::new();
    let thought = [0.25_f32; THOUGHT_DIM];
    let memory = [[0.5_f32; MEMORY_DIM]; MEMORY_SLOTS];
    let tensor = StateTensor::build(
        &events,
        base + 1_300,
        &tempo,
        &neuromod,
        0.7,
        thought,
        memory,
    );
    assert!((tensor.keystroke_delta - 0.3).abs() < 0.01);
    assert!((tensor.idle_duration - 1.0).abs() < 0.01);
    assert_eq!(tensor.to_vector().len(), TENSOR_DIM);
    assert!(tensor.to_vector().iter().all(|value| value.is_finite()));
    assert_eq!(tensor.thought[0], 0.25);
    assert_eq!(tensor.human_context, 0.7);
}

#[test]
fn voice_decoder_penalizes_cliches_and_repeats() {
    let vocabulary = vec![
        "привет".to_owned(),
        "чем могу помочь".to_owned(),
        "код".to_owned(),
    ];
    let mut decoder = VoiceDecoder::new(&vocabulary);
    let mut logits = vec![2.0_f32, 1.0, 0.5, 0.0];
    let touched = decoder.penalize_logits(&mut logits, &[0]);
    assert!(touched >= 2);
    assert!(logits[1] < 0.0);
    assert!(logits[0] < 2.0);
    decoder.remember_reply("привет");
    assert_eq!(decoder.recent_reply_count(), 1);
    assert!(decoder.is_cliche("Рад видеть!"));
    let mut more = vec![1.0_f32; 3];
    let touched = decoder.penalize_vocab_logits(&mut more, &vocabulary, &[]);
    assert!(touched >= 2);
    let calm = NeuromodulatorState::new();
    let warm = decoder.temperature(&calm, 0.0);
    assert!((0.85..=1.15).contains(&warm));
    let mut excited = NeuromodulatorState::new();
    excited.arousal = 1.0;
    excited.dopamine = 1.0;
    assert!(decoder.temperature(&excited, 1.0) > warm);
}

#[test]
fn life_graph_persists_and_recalls_episodes() {
    let root = std::env::temp_dir().join(format!(
        "bpc-neuro-life-{}-{}",
        std::process::id(),
        unix_millis()
    ));
    let episode = bpc_vault::LifeEpisode::new(
        1_700_000_000_000,
        -0.6,
        0.3,
        "late night",
        "устал после сложного дня, но стало спокойнее",
    );
    let stored = bpc_vault::append_episode(&root, &episode);
    assert!(stored.is_ok());
    let id = match stored {
        Ok(node) => node.id,
        Err(_) => String::new(),
    };
    assert!(id.starts_with(bpc_vault::LIFE_PREFIX));
    let recalled = bpc_vault::recall_life(&root, "устал спокойнее", 3);
    assert_eq!(recalled.len(), 1);
    let by_mood = bpc_vault::recall_life_for_state(&root, "устал", -0.5, 3);
    assert_eq!(by_mood.len(), 1);
    let line = bpc_vault::timeline(&root, 5);
    assert_eq!(line.len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn workspace_dialogue_mode_skips_plans_and_records_tensor() {
    let root = std::env::temp_dir().join(format!(
        "bpc-neuro-dialogue-{}-{}",
        std::process::id(),
        unix_millis()
    ));
    let mut workspace = GlobalWorkspace::new();
    let events = vec![console_message("устал, тяжело, выгорел")];
    let plans = vec![PlanCandidate::new(
        "edit-safe",
        "crates/demo.rs",
        "fn x() {}",
        500,
        100,
    )];
    let report = workspace.run_tick(&root, &events, &plans, "устал", true);
    assert_eq!(report.mode, ConversationMode::Dialogue);
    assert!(report.chosen.is_none());
    assert!(!report.outcome.executed);
    assert!(report.state_tensor.human_context >= 0.5);
    assert!(
        workspace
            .remember_episode(&root, "устал вечером", "dialogue")
            .is_ok()
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn greeting_omission_sets_playful_reproach_in_calm_new_session() {
    let root = std::env::temp_dir().join(format!(
        "bpc-neuro-greeting-{}-{}",
        std::process::id(),
        unix_millis()
    ));
    let mut workspace = GlobalWorkspace::new();
    workspace.last_contact_millis =
        unix_millis().saturating_sub(crate::greeting_contact::SESSION_PAUSE_MILLIS + 5_000);
    workspace.neuromod.bonding = 0.8;
    let report = workspace.step(&root, "почему проверка памяти не сошлась с логом?");
    assert!(report.social.greeting_omission);
    assert!(!report.outcome.pain);
    assert!(report.admissibility.best.is_some());
    let policy = crate::speech_policy::SpeechPolicy::from_report(&report);
    assert_eq!(
        policy.social_note,
        crate::speech_policy::SocialNote::PlayfulReproach
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn greeting_omission_is_silent_for_urgent_cargo_failure() {
    let root = std::env::temp_dir().join(format!(
        "bpc-neuro-urgent-{}-{}",
        std::process::id(),
        unix_millis()
    ));
    let mut workspace = GlobalWorkspace::new();
    workspace.last_contact_millis =
        unix_millis().saturating_sub(crate::greeting_contact::SESSION_PAUSE_MILLIS + 5_000);
    workspace.neuromod.bonding = 0.8;
    let report = workspace.step(&root, "cargo упал с ошибкой, срочно почини сборку");
    assert!(!report.social.greeting_omission);
    let policy = crate::speech_policy::SpeechPolicy::from_report(&report);
    assert_eq!(policy.social_note, crate::speech_policy::SocialNote::None);
    assert_eq!(policy.tempo, crate::speech_policy::SpeechTempo::Fast);
    let _ = std::fs::remove_dir_all(&root);
}
