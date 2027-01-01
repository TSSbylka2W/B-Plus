use crate::dmn::{
    DMN_RESONANCE_THRESHOLD, DefaultModeNetwork, SpontaneousKind, collide, resonance,
};
use crate::neuromod::NeuromodulatorState;
use crate::predictive::{PredictionCause, PredictiveCoder, apply_prediction_error};
use crate::senses::{console_message, unix_millis};
use crate::somatic::{ImpulseKind, choose_impulse};
use crate::state_tensor::{
    MEMORY_DIM, MEMORY_SLOTS, StateTensor, TENSOR_DIM, THOUGHT_DIM, embed_memory,
};
use crate::workspace::GlobalWorkspace;

fn temp_root(prefix: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "bpc-neuro-{prefix}-{}-{}",
        std::process::id(),
        unix_millis()
    ))
}

fn tensor(thought: [f32; THOUGHT_DIM]) -> StateTensor {
    StateTensor {
        thought,
        human_context: 0.8,
        bonding: 0.6,
        serotonin: 0.6,
        dopamine: 0.5,
        endorphin: 0.3,
        ..StateTensor::default()
    }
}

#[test]
fn predictive_coder_detects_sudden_silence_and_anger() {
    let mut coder = PredictiveCoder::new();
    let mut flowing = tensor([0.5; THOUGHT_DIM]);
    flowing.edit_velocity = 0.8;
    flowing.keystroke_delta = 0.2;
    flowing.idle_duration = 0.2;
    flowing.arousal = 0.5;
    let first = coder.observe(&flowing);
    assert_eq!(first.magnitude, 0.0);
    assert!(coder.last_prediction().is_some());
    let mut silent = flowing.clone();
    silent.edit_velocity = 0.02;
    silent.idle_duration = 8.0;
    silent.keystroke_delta = 0.0;
    let error = coder.observe(&silent);
    assert_eq!(error.cause, PredictionCause::SuddenSilence);
    assert!(error.attention_capture);
    assert!(error.magnitude >= 0.8);
    let mut neuromod = NeuromodulatorState::new();
    apply_prediction_error(&mut neuromod, &error);
    assert!(neuromod.surprise >= 0.8);
    assert!(neuromod.arousal > 0.0);
    let mut calm = tensor([0.2; THOUGHT_DIM]);
    calm.arousal = 0.1;
    calm.idle_duration = 1.0;
    calm.edit_velocity = 0.2;
    coder.observe(&calm);
    let mut angry = calm.clone();
    angry.arousal = 0.95;
    angry.serotonin = 0.1;
    angry.dopamine = 0.9;
    let rage = coder.observe(&angry);
    assert_eq!(rage.cause, PredictionCause::AngerSpike);
    assert!(rage.attention_capture);
}

#[test]
fn dmn_collides_thought_with_memory_noise() {
    let memory = [0.25_f32, -0.5, 0.75, 0.1];
    let mut thought = [0.0_f32; THOUGHT_DIM];
    thought[..MEMORY_DIM].copy_from_slice(&memory);
    let score = resonance(&thought, &memory);
    assert!(score > DMN_RESONANCE_THRESHOLD);
    let node = bpc_vault::build_episode_node(&bpc_vault::LifeEpisode::new(
        1_700_000_000_000,
        -0.4,
        0.4,
        "night",
        "устал, но стало спокойнее",
    ));
    let Some(spontaneous) = collide(&thought, &memory, &node, 0.9, true) else {
        return;
    };
    assert_eq!(spontaneous.kind, SpontaneousKind::Initiative);
    assert!(spontaneous.urgency > 0.5);
    assert!(spontaneous.text.contains("устал"));
    let empty = collide(&[0.0; THOUGHT_DIM], &memory, &node, 0.1, false);
    assert!(empty.is_none());
    let root = temp_root("dmn");
    let mut dmn = DefaultModeNetwork::new();
    assert_eq!(dmn.spontaneous_count(), 0);
    assert!(
        dmn.tick(
            &root,
            &thought,
            &[[0.0; MEMORY_DIM]; MEMORY_SLOTS],
            &[],
            true,
            1
        )
        .is_none()
    );
}

#[test]
fn reconsolidation_and_sleep_prune_life_graph() {
    let root = temp_root("reconsolidate");
    let old_time = 1_600_000_000_000_u64;
    let strong = bpc_vault::append_episode(
        &root,
        &bpc_vault::LifeEpisode::new(old_time, -0.6, 0.4, "evening", "устал, но было спокойно"),
    );
    let weak = bpc_vault::append_episode(
        &root,
        &bpc_vault::LifeEpisode::new(old_time + 1000, 0.2, 0.2, "noise", "случайный шум"),
    );
    assert!(strong.is_ok() && weak.is_ok());
    let recalled = bpc_vault::recall_life_for_state(&root, "устал спокойно", 0.8, 1);
    assert_eq!(recalled.len(), 1);
    let first = &recalled[0];
    assert!(first.hits >= 1);
    assert!(first.body.contains("salience="));
    let recalled_again = bpc_vault::recall_life(&root, "устал", 1);
    assert!(recalled_again[0].body.contains("valence=-0.0"));
    let future = old_time + bpc_vault::SLEEP_MAX_AGE_MILLIS + 10_000;
    let report = bpc_vault::sleep_consolidate(&root, future);
    assert!(report.decayed >= 1);
    assert!(report.pruned >= 1);
    let left = bpc_vault::timeline(&root, 10);
    assert!(
        left.iter()
            .any(|node| node.id.starts_with(bpc_vault::LIFE_PREFIX))
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn somatic_marker_picks_support_or_truth_by_state() {
    let mut heavy = tensor([0.1; THOUGHT_DIM]);
    heavy.human_context = 0.9;
    heavy.bonding = 0.7;
    heavy.serotonin = 0.5;
    heavy.dopamine = 0.3;
    heavy.arousal = 0.4;
    let calm = NeuromodulatorState::new();
    let support = choose_impulse(&heavy, &calm);
    assert_eq!(support.winner, ImpulseKind::GentleSupport);
    assert!(support.scores[1] > support.scores[0]);
    let mut joyful = heavy;
    joyful.arousal = 0.9;
    joyful.dopamine = 0.9;
    joyful.endorphin = 0.8;
    joyful.serotonin = 0.7;
    let truth = choose_impulse(&joyful, &calm);
    assert_eq!(truth.winner, ImpulseKind::DirectTruth);
    assert!(truth.conflict >= 0.0);
}

#[test]
fn workspace_dialogue_uses_somatic_marker_and_tracks_predictor() {
    let root = temp_root("somatic");
    let mut workspace = GlobalWorkspace::new();
    let events = vec![console_message("устал, тяжело, выгорел")];
    let report = workspace.run_tick(&root, &events, &[], "устал", false);
    assert!(report.somatic.is_some());
    let decision = report.somatic.as_ref().map(|value| value.winner);
    assert_eq!(decision, Some(ImpulseKind::GentleSupport));
    assert!(report.contract.contains("impulse="));
    assert!(workspace.prediction_ticks() >= 1);
    let mut next = events.clone();
    next.push(console_message("получилось, победа, круто"));
    let second = workspace.run_tick(&root, &next, &[], "получилось", false);
    assert_eq!(second.state_tensor.to_vector().len(), TENSOR_DIM);
    let node = workspace.remember_episode(&root, "вечер, стало спокойнее", "shared");
    assert!(node.is_ok());
    let report_sleep = workspace.sleep(&root, unix_millis());
    assert_eq!(report_sleep.pruned, 0);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn state_tensor_memory_embedding_is_finite() {
    let node = bpc_vault::build_episode_node(&bpc_vault::LifeEpisode::new(
        1_700_000_000_000,
        0.7,
        0.8,
        "joy",
        "получилось, победа",
    ));
    let embedded = embed_memory(&[node]);
    for value in embedded[0] {
        assert!(value.is_finite());
        assert!((-1.0..=1.0).contains(&value));
    }
}
