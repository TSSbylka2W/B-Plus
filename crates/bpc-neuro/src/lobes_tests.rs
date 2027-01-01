use super::{
    LobeActivation, LobeKind, activation_from_query, lobe_bridge_embedding, lobe_control,
    state_salt,
};
use crate::state_conditioning::state_prefix;
use crate::state_tensor::{MEMORY_DIM, MEMORY_SLOTS, StateTensor};

#[test]
fn greeting_keeps_speech_dominant() {
    let activation = activation_from_query("ало, как дела у тебя?");
    assert_eq!(activation.dominant(), LobeKind::Speech);
    assert!(!activation.engineering_requested());
    assert!(!activation.dream_requested());
    assert!(!activation.world_requested());
}

#[test]
fn technical_query_requests_engineering_lobe() {
    let activation = activation_from_query("напиши код на rust fn sum(a: i64)");
    assert_eq!(activation.dominant(), LobeKind::Engineering);
    assert!(activation.engineering_requested());
}

#[test]
fn imaginative_query_requests_dream_lobe() {
    let activation = activation_from_query("придумай метафору и ассоциацию про сон");
    assert_eq!(activation.dominant(), LobeKind::Dream);
    assert!(activation.dream_requested());
}

#[test]
fn consequence_query_requests_world_lobe() {
    let activation = activation_from_query("что если риск и последствия плана?");
    assert_eq!(activation.dominant(), LobeKind::World);
    assert!(activation.world_requested());
}

#[test]
fn grounding_line_reports_all_lobes() {
    let activation = LobeActivation {
        speech: 0.4,
        engineering: 0.7,
        dream: 0.1,
        world: 0.2,
        opt: 0.0,
    };
    let line = activation.grounding_line();
    assert!(line.contains("dominant=engineering"));
    assert!(line.contains("speech=0.40"));
    assert!(line.contains("world=0.20"));
}

#[test]
fn speech_bridge_matches_state_prefix_and_lobes_differ() {
    let tensor = StateTensor {
        arousal: 0.4,
        bonding: 0.7,
        dopamine: 0.6,
        thought: [0.1, -0.2, 0.3, 0.4, -0.5, 0.6, 0.7, -0.8],
        ..StateTensor::default()
    };
    let speech = lobe_control(&tensor, LobeKind::Speech);
    assert_eq!(speech.active_bits(), state_prefix(&tensor).active_bits());
    let engineering = lobe_control(&tensor, LobeKind::Engineering);
    assert_ne!(engineering.active_bits(), speech.active_bits());
    let salt = state_salt(&engineering);
    assert_eq!(salt, state_salt(&engineering));
    assert!(salt > 0);
}

#[test]
fn memory_bridge_embeds_tensor_and_memory_into_7d_state() {
    let tensor = StateTensor::default();
    let memory = [[0.25_f32; MEMORY_DIM]; MEMORY_SLOTS];
    let dream = lobe_bridge_embedding(&tensor, &memory, LobeKind::Dream);
    let world = lobe_bridge_embedding(&tensor, &memory, LobeKind::World);
    let dream_bits = dream.active_bits();
    assert_ne!(dream_bits.len(), 0);
    assert_ne!(dream_bits, world.active_bits());
}
