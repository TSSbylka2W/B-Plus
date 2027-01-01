use super::{SimulationStep, WORLD_MODEL_MAX_STEPS, WORLD_MODEL_MIN_STEPS};
use crate::liquid_time::finite_f32;
use crate::semantic_topology::mix64;
use crate::state_tensor::THOUGHT_DIM;

pub(super) struct EvolveState {
    pub(super) activation: f32,
    pub(super) coherence: f32,
    pub(super) novelty: f32,
    pub(super) risk: f32,
}

pub(super) fn unit(value: f32) -> f32 {
    finite_f32(value).clamp(0.0, 1.0)
}

pub(super) fn rms(thought: &[f32; THOUGHT_DIM]) -> f32 {
    let mut sum = 0.0_f32;
    for value in thought {
        let clean = finite_f32(*value);
        sum = clean.mul_add(clean, sum);
    }
    (sum / 8.0).sqrt().clamp(0.0, 1.0)
}

pub(super) fn step_count(novelty_milli: i32, coherence_milli: i32) -> usize {
    let energy = novelty_milli.max(0).saturating_add(coherence_milli.max(0));
    let extra = usize::try_from(energy / 700).unwrap_or(0);
    extra.clamp(0, WORLD_MODEL_MAX_STEPS - WORLD_MODEL_MIN_STEPS) + WORLD_MODEL_MIN_STEPS
}

pub(super) fn jitter(seed: u64, index: usize) -> f32 {
    let mixed = mix64(seed ^ u64::try_from(index).unwrap_or(0).wrapping_mul(0x9e37_79b9));
    let small = (mixed & 0xffff) as u16;
    f32::from(small) / 32767.5 - 1.0
}

pub(super) fn evolve(
    seed: u64,
    index: usize,
    thought: &[f32; THOUGHT_DIM],
    base_coherence: f32,
    affect: f32,
    state: &EvolveState,
) -> (EvolveState, f32) {
    let noise = jitter(seed, index);
    let slot = index % THOUGHT_DIM;
    let thought_term = finite_f32(thought.get(slot).copied().unwrap_or(0.0)) * 0.15;
    let next_activation = unit(noise.mul_add(
        0.08,
        state.novelty.mul_add(
            0.12,
            base_coherence.mul_add(0.25, state.activation.mul_add(0.55, thought_term)),
        ),
    ));
    let next_coherence =
        unit(base_coherence.mul_add(0.06, next_activation.mul_add(0.22, state.coherence * 0.72)));
    let next_novelty = unit(
        noise.mul_add(
            0.05,
            state
                .novelty
                .mul_add(0.70, (1.0 - base_coherence).mul_add(0.15, 0.10)),
        ),
    );
    let next_risk = unit(
        noise.abs().mul_add(
            0.05,
            (1.0 - next_activation)
                .mul_add(0.10, affect.min(0.0).abs().mul_add(0.12, state.risk * 0.75)),
        ),
    );
    let blend = next_coherence.mul_add(0.5, next_novelty * 0.5);
    let damping = next_risk.mul_add(-0.5, 1.0);
    let vivid = next_activation.mul_add(0.25, 0.75);
    let breakthrough = unit(blend * damping * vivid);
    (
        EvolveState {
            activation: next_activation,
            coherence: next_coherence,
            novelty: next_novelty,
            risk: next_risk,
        },
        breakthrough,
    )
}

pub(super) fn step_narrative(index: usize, step: &SimulationStep) -> String {
    format!(
        "Шаг {}: образ {:.2}, связность {}‰, новизна {}‰, риск {}‰, прорыв {}‰.",
        index + 1,
        f32::from(i16::try_from(step.activation_milli.clamp(0, 1000)).unwrap_or(0)) / 1000.0,
        step.coherence_milli,
        step.novelty_milli,
        step.risk_milli,
        step.breakthrough_milli
    )
}
