use super::{
    WORLD_MODEL_BRIDGE_COOLDOWN_MILLIS, WORLD_MODEL_MAX_STEPS, WORLD_MODEL_MIN_STEPS,
    WorldModelInput, WorldModelSimulator,
};
use crate::neuromod::NeuromodulatorState;
use crate::state_tensor::THOUGHT_DIM;

fn input<'a>(
    thought: &'a [f32; THOUGHT_DIM],
    neuromod: &'a NeuromodulatorState,
    coherence: i32,
    novelty: i32,
    valence: i32,
    now: u64,
) -> WorldModelInput<'a> {
    WorldModelInput {
        thought,
        neuromod,
        scene_title: "тёплый вечер",
        scene_narrative: "образ связи и будущего разговора",
        coherence_milli: coherence,
        novelty_milli: novelty,
        valence_milli: valence,
        now_millis: now,
    }
}

#[test]
fn strong_image_simulates_trajectory_and_forms_hypothesis_not_fact() {
    let thought = [0.8_f32; THOUGHT_DIM];
    let mut neuromod = NeuromodulatorState::new();
    neuromod.arousal = 0.7;
    let mut simulator = WorldModelSimulator::new();
    let simulation = simulator.observe(&input(&thought, &neuromod, 820, 760, 400, 10_000));
    assert!(simulation.steps.len() >= WORLD_MODEL_MIN_STEPS);
    assert!(simulation.steps.len() <= WORLD_MODEL_MAX_STEPS);
    assert!(simulation.breakthrough_milli >= 620);
    assert!(simulation.strong);
    assert!(!simulation.hypothesis.is_fact);
    assert!(simulation.hypothesis.statement.contains("не факт"));
    assert!(
        simulation
            .hypothesis
            .bplus_source
            .contains("fn imagined_hypothesis")
    );
    assert!(simulation.coherence_milli > 0);
    assert_eq!(simulator.simulations(), 1);
    assert!(simulator.can_bridge(10_000));
}

#[test]
fn flat_thought_produces_noisy_weak_simulation() {
    let thought = [0.0_f32; THOUGHT_DIM];
    let neuromod = NeuromodulatorState::new();
    let mut simulator = WorldModelSimulator::new();
    let simulation = simulator.observe(&input(&thought, &neuromod, 180, 120, -600, 20_000));
    assert!(simulation.steps.len() >= WORLD_MODEL_MIN_STEPS);
    assert!(!simulation.strong);
    assert!(simulation.noise_milli >= simulation.breakthrough_milli || simulation.risk_milli > 300);
    assert!(simulation.narrative.contains("образ остаётся внутренним"));
}

#[test]
fn bridge_updates_confidence_and_respects_cooldown() {
    let thought = [0.7_f32; THOUGHT_DIM];
    let neuromod = NeuromodulatorState::new();
    let mut simulator = WorldModelSimulator::new();
    let mut simulation = simulator.observe(&input(&thought, &neuromod, 850, 780, 300, 30_000));
    assert!(simulation.strong);
    let before = simulation.hypothesis.confidence_milli;
    simulator.mark_bridged(&mut simulation, true, "принято компилятором");
    assert!(simulation.bridged);
    assert!(simulation.hypothesis.confidence_milli > before);
    assert!(!simulator.can_bridge(30_000 + WORLD_MODEL_BRIDGE_COOLDOWN_MILLIS - 1));
    assert!(simulator.can_bridge(30_000 + WORLD_MODEL_BRIDGE_COOLDOWN_MILLIS));
}
